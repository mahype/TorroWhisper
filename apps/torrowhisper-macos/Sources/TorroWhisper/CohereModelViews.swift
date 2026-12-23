import SwiftUI

/// Progress of preparing Cohere Transcribe 2: a bar while it downloads, a
/// spinner while Core ML loads it.
struct CohereProgressView: View {
    let status: CohereModelStatusDTO
    @Environment(\.locale) private var locale

    var body: some View {
        if let basisPoints = status.progressBasisPoints {
            HStack(spacing: 8) {
                ProgressView(value: Double(basisPoints) / 10_000.0)
                    .accessibilityLabel(String(format: L("Downloading %@", locale: locale), status.displayLabel))
                    .accessibilityValue("\(basisPoints / 100)%")
                Text(verbatim: "\(basisPoints / 100) %")
                    .font(.caption)
                    .foregroundStyle(.smallText)
                    .monospacedDigit()
                    .accessibilityHidden(true)
            }
        } else if status.isPreparing {
            ProgressView()
                .controlSize(.small)
                .accessibilityLabel(String(format: L("Preparing %@ …", locale: locale), status.displayLabel))
        }
    }
}

/// Entry for Cohere Transcribe 2 in the model manager (#71).
struct CohereModelTile: View {
    @ObservedObject var model: AppModel
    @Environment(\.locale) private var locale

    private var status: CohereModelStatusDTO { model.cohereStatus }

    var body: some View {
        let isSelected = model.settings.transcriptionBackend == .cohere

        VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 10) {
                VStack(alignment: .leading, spacing: 2) {
                    HStack(spacing: 6) {
                        Text(status.displayLabel)
                            .font(.body.weight(.medium))
                        if isSelected && status.isActive {
                            TorroStatusChip(text: L("Active", locale: locale), color: .green)
                        }
                    }
                    Text(
                        "Large model for 14 languages, including German and English. Slower than Parakeet, no live text.",
                        bundle: .module
                    )
                    .font(.caption)
                    .foregroundStyle(.smallText)
                    .fixedSize(horizontal: false, vertical: true)
                }
                Spacer(minLength: 8)
                VStack(alignment: .trailing, spacing: 2) {
                    Text(model.cohereSizeText)
                        .font(.caption)
                        .foregroundStyle(.smallText)
                        .monospacedDigit()
                    if status.isInstalled {
                        Text("Installed", bundle: .module)
                            .font(.caption2)
                            .foregroundStyle(.smallText)
                    }
                }
            }

            if status.isPreparing || status.error != nil {
                CohereProgressView(status: status)
                Text(L(status.summary, locale: locale))
                    .font(.caption)
                    .foregroundStyle(.smallText)
                    .fixedSize(horizontal: false, vertical: true)
                if let error = status.error {
                    Text(error)
                        .font(.caption)
                        .foregroundStyle(.smallText)
                        .fixedSize(horizontal: false, vertical: true)
                }
            }

            HStack(spacing: 10) {
                Spacer()
                if isSelected {
                    if status.error != nil {
                        Button {
                            model.prepareCohere()
                        } label: {
                            Text("Try again", bundle: .module)
                        }
                    }
                } else {
                    // Also removes what a stopped download left behind.
                    if status.hasFiles {
                        Button {
                            model.deleteCohere()
                        } label: {
                            Text("Delete", bundle: .module)
                        }
                    }
                    Button {
                        model.useCohere()
                    } label: {
                        if status.isInstalled {
                            Text("Use", bundle: .module)
                        } else {
                            Text("Download and use", bundle: .module)
                        }
                    }
                }
            }
        }
        .padding(.vertical, 4)
    }
}
