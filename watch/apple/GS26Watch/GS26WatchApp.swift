import SwiftUI

@main
struct GS26WatchApp: App {
    @StateObject private var link: PhoneLink
    @StateObject private var location = LocationService()
    @StateObject private var voice: VoiceSession
    @StateObject private var search = SearchModel()
    /// The same link, for the background task (outside any view).
    private let backgroundLink: PhoneLink

    init() {
        let link = PhoneLink()
        backgroundLink = link
        _link = StateObject(wrappedValue: link)
        _voice = StateObject(wrappedValue: VoiceSession(link: link))
    }

    var body: some Scene {
        WindowGroup {
            RootView()
                .environmentObject(link)
                .environmentObject(location)
                .environmentObject(voice)
                .environmentObject(search)
        }
        // The phone's latest snapshot (application context), provisioning
        // and map tiles arrive while the app is suspended; watchOS wakes it
        // to take them so the next wrist raise shows recent data.
        .backgroundTask(.watchConnectivity) { [backgroundLink] in
            await backgroundLink.finishBackgroundDelivery()
        }
    }
}
