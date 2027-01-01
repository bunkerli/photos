import BunkerliFinder

// The File Provider extension's executable: its entry point is NSExtensionMain (linked with
// `-e _NSExtensionMain`), which loads the principal class named in Info.plist. This keeps the
// class linked in.
_ = FileProviderExtension.self
