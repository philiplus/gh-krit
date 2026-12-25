# Android client

Scores GitHub repos, previews fixes and applies them, from Android 8 on. It's Kotlin and Jetpack Compose, and only draws what the engine returns. `mise.toml` here pins the tools, and mise uses it inside this folder.

## Set up a machine

This downloads about 5 GB from Google. Read the [SDK licence](https://developer.android.com/studio/terms) first; installing accepts it.

```sh
cd clients/android
mise trust && mise install
mise exec -- android --no-metrics sdk install platform-tools emulator cmdline-tools/latest \
  platforms/android-37.2 build-tools/37.0.0 ndk/30.0.16248370
mise exec -- android --no-metrics emulator create medium_phone
```

`--no-metrics` stops the Android CLI from sending usage data to Google.

## Build and run

```sh
mise exec -- ./gradlew assembleDebug lintDebug
mise exec -- android --no-metrics emulator start medium_phone
~/Android/Sdk/platform-tools/adb install -r app/build/outputs/apk/debug/app-debug.apk
```

Gradle runs `engine.sh`, which builds the engine for phones (`arm64-v8a`) and the emulator (`x86_64`) and generates its Kotlin code. Neither is committed.

To use your own phone, turn on USB debugging in its developer options, connect it, and run the same `adb install`.

## Where things are

- `AppModel.kt`: everything the screens show, and every call to the engine. Those calls block, so they run off the UI thread.
- `KeystoreStore.kt`: keeps the sign-in, encrypted with a key from the Android Keystore. It's left out of backups.
- `*Page.kt`: one file per screen. Text from a repository is drawn as plain text, never as markup or links.
- `res/drawable`: [Material Symbols](https://github.com/google/material-design-icons) by Google, Apache 2.0.
