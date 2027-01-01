// The Finder error UI extension's executable: its entry point is NSExtensionMain (linked with
// `-e _NSExtensionMain`), which loads the principal class named in Info.plist.
#if os(macOS)
_ = FinderErrorController.self
#endif
