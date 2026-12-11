import SwiftUI

/// One-time notice after the update that removed Parakeet TDT v3, shown while
/// its files are still on disk. Installations that dictated with v3 now use
/// Parakeet Ultra, which downloads like on any model switch. The old files are
/// only deleted when the user asks for it: "Keep for now" hides this window,
/// and Settings keeps offering the deletion.
struct ParakeetV3RemovalNoticeView: View {
    @ObservedObject var model: AppModel
    var onClose: () -> Void
    @Environment(\.locale) private var locale

    var body: some View {
        let usesUltra = model.settings.transcriptionBackend == .parakeet
            && model.effectiveParakeetModel == .ultra
        let ultraSize = model.parakeetInfo(.ultra).map {
            ByteCountFormatter.string(fromByteCount: Int64($0.approxSizeBytes), countStyle: .file)
        } ?? ""

        TorroSheetFrame(
            symbol: "waveform",
            title: Text("Parakeet TDT v3 was removed", bundle: .module),
            subtitle: Text("Parakeet Ultra replaces it: same 25 languages and speed, fewer recognition errors.", bundle: .module)
        ) {
            VStack(alignment: .leading, spacing: 14) {
                if usesUltra {
                    Label {
                        Text(
                            String(
                                format: L("TorroWhisper now uses Parakeet Ultra and downloads it if needed (about %@). Dictation works again once it is ready.", locale: locale),
                                ultraSize
                            )
                        )
                        .fixedSize(horizontal: false, vertical: true)
                    } icon: {
                        Image(systemName: "arrow.down.circle")
                            .foregroundStyle(Color.torroAccent)
                    }
                }

                Label {
                    Text(
                        String(
                            format: L("The old model still takes up about %@ on your Mac. You can delete it now or later in Settings.", locale: locale),
                            model.legacyParakeetV3SizeText ?? ""
                        )
                    )
                    .fixedSize(horizontal: false, vertical: true)
                } icon: {
                    Image(systemName: "internaldrive")
                        .foregroundStyle(Color.torroAccent)
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.horizontal, 20)
            .padding(.vertical, 18)
        } footer: {
            Button {
                model.dismissParakeetV3RemovalNotice()
                onClose()
            } label: {
                Text("Keep for now", bundle: .module)
            }
            .keyboardShortcut(.cancelAction)

            Button {
                model.deleteLegacyParakeetV3()
                model.dismissParakeetV3RemovalNotice()
                onClose()
            } label: {
                Text("Delete old model", bundle: .module)
            }
            .buttonStyle(.borderedProminent)
        }
        .frame(width: 460)
    }
}
