// SpeechAnalyzer can only be called from Swift. This is the whole bridge.

import AVFoundation
import Foundation
import Speech

private struct Line: Encodable {
    let start: Double
    let end: Double
    let text: String
}

/// Calls `done` once, with a JSON list of lines or with an error text.
@_cdecl("boncuk_captions")
public func captions(
    path: UnsafePointer<CChar>, locale: UnsafePointer<CChar>, context: UnsafeMutableRawPointer,
    done: @escaping @convention(c) (UnsafeMutableRawPointer, Bool, UnsafePointer<CChar>) -> Void
) {
    let url = URL(fileURLWithPath: String(cString: path))
    let locale = Locale(identifier: String(cString: locale))
    nonisolated(unsafe) let context = context
    Task.detached {
        do {
            guard #available(macOS 26, *) else { throw Problem("captions need macOS 26") }
            let data = try JSONEncoder().encode(try await transcribe(url, locale))
            String(decoding: data, as: UTF8.self).withCString { done(context, true, $0) }
        } catch {
            "\(error.localizedDescription)".withCString { done(context, false, $0) }
        }
    }
}

@_cdecl("boncuk_captions_available")
public func captionsAvailable() -> Bool {
    if #available(macOS 26, *) { true } else { false }
}

private struct Problem: LocalizedError {
    let errorDescription: String?
    init(_ text: String) { errorDescription = text }
}

@available(macOS 26, *)
private func transcribe(_ url: URL, _ wanted: Locale) async throws -> [Line] {
    guard let locale = await DictationTranscriber.supportedLocale(equivalentTo: wanted) else {
        throw Problem("this language is not supported on this Mac")
    }
    let transcriber = DictationTranscriber(
        locale: locale, contentHints: [], transcriptionOptions: [.punctuation], reportingOptions: [],
        attributeOptions: [.audioTimeRange])
    // macOS keeps the language model. The first time it may have to fetch it.
    if let request = try await AssetInventory.assetInstallationRequest(supporting: [transcriber]) {
        try await request.downloadAndInstall()
    }
    let file = try AVAudioFile(forReading: url)
    let analyzer = SpeechAnalyzer(modules: [transcriber])
    async let lines = collect(transcriber)
    if let last = try await analyzer.analyzeSequence(from: file) {
        try await analyzer.finalizeAndFinish(through: last)
    } else {
        await analyzer.cancelAndFinishNow()
    }
    return try await lines
}

/// Joins words into lines short enough to read at a glance.
@available(macOS 26, *)
private func collect(_ transcriber: DictationTranscriber) async throws -> [Line] {
    var lines: [Line] = []
    var text = "", start = 0.0, end = 0.0
    func close() {
        let clean = text.trimmingCharacters(in: .whitespacesAndNewlines)
        if !clean.isEmpty { lines.append(Line(start: start, end: end, text: clean)) }
        text = ""
    }
    for try await result in transcriber.results {
        for run in result.text.runs {
            let word = String(result.text[run.range].characters)
            if let range = run.audioTimeRange {
                if !text.isEmpty, range.start.seconds - end > 0.8 || text.count + word.count > 60 { close() }
                if text.isEmpty { start = range.start.seconds }
                end = range.end.seconds
            }
            text += word
            if let last = word.trimmingCharacters(in: .whitespaces).last, ".?!。？！".contains(last) { close() }
        }
    }
    close()
    return lines
}
