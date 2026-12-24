# Android client

Not written yet (KRIT-14). The toolchain is ready: `mise.toml` here pins the tools, and mise uses it inside this folder.

## Set up a machine

This downloads about 5 GB from Google. Read the [SDK licence](https://developer.android.com/studio/terms) first; installing accepts it.

```sh
cd clients/android
mise trust && mise install
mise exec -- android --no-metrics sdk install platform-tools emulator cmdline-tools/latest \
  platforms/android-37.0 build-tools/37.0.0 ndk/30.0.16248370
mise exec -- android --no-metrics emulator create medium_phone
```

`--no-metrics` stops the Android CLI from sending usage data to Google.

## Build the engine for Android

```sh
mise exec -- cargo ndk -t arm64-v8a -t x86_64 --platform 26 --manifest-path ../../Cargo.toml build -p krit-core
```

`arm64-v8a` is for phones, `x86_64` for the emulator. Start that with `mise exec -- android --no-metrics emulator start medium_phone`.
