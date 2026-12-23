//! Unified model registry.
//!
//! Builds one flat list of every locally-available and cloud model so the UI
//! and (later) the chat plugin select from a single source. A model that is
//! already on disk is reported once with its real availability and reused —
//! never offered for a duplicate download.
//!
//! Local presets, custom GGUF and cloud entries are cheap/synchronous and built
//! here. Remote Ollama / LM Studio models stay behind the on-demand
//! `ow_list_remote_models` path (a network call) and are merged in the UI, so
//! the registry never blocks the poll loop.

use std::path::PathBuf;

use torrowhisper_core::{
    AppSettings, CustomLlmSource, LlmAvailability, LlmBackendKind, LlmModelLifecycle, LlmModelRef,
    LlmPreset, LlmRegistryEntryDto,
};

use super::cloud_catalog::{CLOUD_CATALOG, Status};
use super::keychain;
use crate::llm_model_manager::{self, LlmModelDownloadManager, LlmModelIntegrity};

/// Assembles the local + cloud registry. Cheap and synchronous — safe to call
/// from the FFI/poll path. Reflects live download progress.
pub(crate) fn build(
    settings: &AppSettings,
    downloads: &LlmModelDownloadManager,
) -> Vec<LlmRegistryEntryDto> {
    build_inner(settings, Some(downloads))
}

/// Same registry without a live download manager: nothing is reported as
/// `Downloading`, everything else (Ready / Downloadable / Corrupt / NeedsApiKey)
/// is resolved from settings + disk. Dependency-free variant the plugin host
/// hands to plugins ([`crate::plugin_api`]).
pub(crate) fn build_static(settings: &AppSettings) -> Vec<LlmRegistryEntryDto> {
    build_inner(settings, None)
}

fn build_inner(
    settings: &AppSettings,
    downloads: Option<&LlmModelDownloadManager>,
) -> Vec<LlmRegistryEntryDto> {
    let mut entries = Vec::new();

    let apple_availability = if super::apple_foundation::is_available() {
        LlmAvailability::Ready
    } else {
        LlmAvailability::Unavailable
    };
    entries.push(entry(
        LlmModelRef::AppleSystem,
        LlmBackendKind::AppleFoundation,
        "Apple Foundation Models".to_owned(),
        super::apple_foundation::availability_detail(),
        apple_availability,
        None,
    ));

    for preset in LlmPreset::ALL {
        let (availability, progress) = match downloads {
            Some(d) if d.is_downloading_preset(preset) => {
                (LlmAvailability::Downloading, d.progress_basis_points())
            }
            _ => {
                let Ok(path) = llm_model_manager::default_llm_model_path(preset) else {
                    continue;
                };
                (
                    integrity_to_availability(llm_model_manager::gguf_file_integrity(
                        &path,
                        preset.accepted_sizes(),
                    )),
                    None,
                )
            }
        };
        entries.push(entry(
            LlmModelRef::LocalPreset { preset },
            LlmBackendKind::LocalGguf,
            preset.display_label().to_owned(),
            preset.approx_size_label().to_owned(),
            availability,
            progress,
        ));
    }

    for custom in &settings.custom_llm_models {
        let (availability, progress) = match downloads {
            Some(d) if d.is_downloading_custom(&custom.id) => {
                (LlmAvailability::Downloading, d.progress_basis_points())
            }
            _ => {
                let path = match &custom.source {
                    CustomLlmSource::LocalPath { path } => PathBuf::from(path),
                    CustomLlmSource::DownloadUrl { .. } => {
                        match llm_model_manager::default_custom_llm_path(&custom.id) {
                            Ok(path) => path,
                            Err(_) => continue,
                        }
                    }
                };
                (
                    integrity_to_availability(llm_model_manager::gguf_file_integrity(&path, &[])),
                    None,
                )
            }
        };
        entries.push(entry(
            LlmModelRef::LocalCustom {
                id: custom.id.clone(),
            },
            LlmBackendKind::LocalGguf,
            custom.name.clone(),
            "Custom GGUF".to_owned(),
            availability,
            progress,
        ));
    }

    entries.extend(cloud_entries(settings, keychain::has_api_key));

    // Remote Ollama / LM Studio models exist in the registry *only* once the user
    // enabled them — there is no static catalog to discover them from offline.
    // Reconstruct each enabled remote id into an entry without a network call (the
    // live fetch is just a discovery aid in the management UI). Reachability isn't
    // probed here, so a configured model is reported `Ready`; a failed request
    // surfaces its own error. `stable_id()` round-trips the id exactly, so these
    // never duplicate a catalog entry.
    for id in &settings.enabled_model_ids {
        let (model_ref, backend_kind, detail) = if let Some(name) = id.strip_prefix("ollama:") {
            (
                LlmModelRef::Ollama {
                    model_name: name.to_owned(),
                },
                LlmBackendKind::Ollama,
                "Ollama · remote",
            )
        } else if let Some(name) = id.strip_prefix("lmstudio:") {
            (
                LlmModelRef::LmStudio {
                    model_name: name.to_owned(),
                },
                LlmBackendKind::LmStudio,
                "LM Studio · remote",
            )
        } else {
            continue;
        };
        let display_name = match &model_ref {
            LlmModelRef::Ollama { model_name } | LlmModelRef::LmStudio { model_name } => {
                model_name.clone()
            }
            _ => unreachable!("only ollama/lmstudio refs are built above"),
        };
        entries.push(entry(
            model_ref,
            backend_kind,
            display_name,
            detail.to_owned(),
            LlmAvailability::Ready,
            None,
        ));
    }

    // One final pass stamps the app-wide enable state onto every entry: literal
    // membership of `enabled_model_ids` (the "empty = show all" fallback lives in
    // the pickers).
    for item in &mut entries {
        item.enabled = settings
            .enabled_model_ids
            .iter()
            .any(|id| id == &item.stable_id);
    }

    entries
}

fn integrity_to_availability(integrity: LlmModelIntegrity) -> LlmAvailability {
    match integrity {
        LlmModelIntegrity::Valid => LlmAvailability::Ready,
        LlmModelIntegrity::Corrupt { .. } => LlmAvailability::Corrupt,
        LlmModelIntegrity::Missing => LlmAvailability::Downloadable,
    }
}

fn entry(
    model_ref: LlmModelRef,
    backend_kind: LlmBackendKind,
    display_name: String,
    detail: String,
    availability: LlmAvailability,
    progress_basis_points: Option<u16>,
) -> LlmRegistryEntryDto {
    LlmRegistryEntryDto {
        stable_id: model_ref.stable_id(),
        model_ref,
        backend_kind,
        display_name,
        detail,
        availability,
        // Filled in one final pass in `build_inner` from `enabled_model_ids`.
        enabled: false,
        lifecycle: LlmModelLifecycle::Current,
        shutdown_date: None,
        progress_basis_points,
    }
}

/// The offered cloud models, plus older ones the user has selected or enabled:
/// those stay visible and are marked, so a stored choice never just vanishes.
fn cloud_entries(
    settings: &AppSettings,
    has_api_key: impl Fn(LlmBackendKind) -> bool,
) -> Vec<LlmRegistryEntryDto> {
    let mut entries = Vec::new();
    for model in CLOUD_CATALOG {
        let model_ref = model.model_ref();
        let stable_id = model_ref.stable_id();
        let in_use = settings.active_post_processing_model.as_ref() == Some(&model_ref)
            || settings.enabled_model_ids.contains(&stable_id);
        if model.status != Status::Current && !in_use {
            continue;
        }

        let kind = model.backend;
        let (availability, detail) = if model.status == Status::Retired {
            (
                LlmAvailability::Unavailable,
                "Cloud · no longer offered".to_owned(),
            )
        } else if has_api_key(kind) {
            (LlmAvailability::Ready, format!("Cloud · {}", kind.label()))
        } else {
            (
                LlmAvailability::NeedsApiKey,
                "Cloud · needs API key".to_owned(),
            )
        };
        let mut item = entry(
            model_ref,
            kind,
            model.label.to_owned(),
            detail,
            availability,
            None,
        );
        item.lifecycle = model.lifecycle();
        item.shutdown_date = model.shutdown_date().map(str::to_owned);
        entries.push(item);
    }
    entries
}

#[cfg(test)]
mod tests {
    // Tests stay Keychain-free on purpose: reading an existing item can prompt
    // for access from a non-app test binary on macOS. `build()` touches the
    // Keychain for cloud availability, so it is exercised via the FFI/app, not
    // here — these cover the pure pieces.
    use super::*;

    fn find<'a>(
        entries: &'a [LlmRegistryEntryDto],
        stable_id: &str,
    ) -> Option<&'a LlmRegistryEntryDto> {
        entries.iter().find(|entry| entry.stable_id == stable_id)
    }

    #[test]
    fn a_fresh_install_only_sees_current_cloud_models() {
        let entries = cloud_entries(&AppSettings::default(), |_| true);
        assert!(find(&entries, "openai:gpt-6-luna").is_some());
        assert!(entries.iter().all(|entry| {
            entry.model_ref.is_cloud()
                && entry.lifecycle == LlmModelLifecycle::Current
                && entry.availability == LlmAvailability::Ready
        }));
    }

    #[test]
    fn stored_old_model_id_survives_and_stays_selectable() {
        let mut settings: AppSettings = serde_json::from_value(serde_json::json!({
            "active_post_processing_model": {
                "kind": "open_ai_compatible", "provider": "open_ai", "model_name": "gpt-4o"
            },
            "enabled_model_ids": ["anthropic:claude-haiku-4-5"]
        }))
        .expect("old settings");
        settings.normalize();

        let entries = cloud_entries(&settings, |_| true);
        let selected = find(&entries, "openai:gpt-4o").expect("selected model stays");
        assert_eq!(
            settings.active_post_processing_model.as_ref(),
            Some(&selected.model_ref)
        );
        assert_eq!(selected.lifecycle, LlmModelLifecycle::Outdated);
        assert_eq!(selected.shutdown_date.as_deref(), Some("2027-01-14"));
        assert_eq!(selected.availability, LlmAvailability::Ready);

        let enabled = find(&entries, "anthropic:claude-haiku-4-5").expect("enabled model stays");
        assert_eq!(enabled.lifecycle, LlmModelLifecycle::Outdated);
        assert_eq!(enabled.shutdown_date, None);

        // Never used, so not offered.
        assert!(find(&entries, "openai:gpt-4o-mini").is_none());
    }

    #[test]
    fn retired_model_stays_visible_but_unusable() {
        let settings = AppSettings {
            active_post_processing_model: Some(LlmModelRef::Gemini {
                model_name: "gemini-2.5-flash".to_owned(),
            }),
            ..AppSettings::default()
        };
        for has_key in [true, false] {
            let entries = cloud_entries(&settings, |_| has_key);
            let entry = find(&entries, "gemini:gemini-2.5-flash").expect("stays visible");
            assert_eq!(entry.lifecycle, LlmModelLifecycle::Retired);
            assert_eq!(entry.availability, LlmAvailability::Unavailable);
        }
    }

    #[test]
    fn integrity_maps_to_availability() {
        assert_eq!(
            integrity_to_availability(LlmModelIntegrity::Valid),
            LlmAvailability::Ready
        );
        assert_eq!(
            integrity_to_availability(LlmModelIntegrity::Missing),
            LlmAvailability::Downloadable
        );
        assert!(matches!(
            integrity_to_availability(LlmModelIntegrity::Corrupt {
                reason: "bad".to_owned()
            }),
            LlmAvailability::Corrupt
        ));
    }
}
