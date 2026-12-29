# Contributing

Thank you for looking in here. Reports of what went wrong, small fixes and better words in either language are the easiest way
in. For something larger, open an issue first, so that nobody writes for nothing.

## Something is broken, or missing

[Open an issue](../../issues/new/choose). The most useful reports say what you did, what you expected and what happened, and
bring the file that shows it, or a small one that behaves the same. Never attach a text that is private.

What endangers people's files or computers goes through a [private report](SECURITY.md) instead.

## Building

You need Rust 1.93 or later. What each system needs besides is in [docs/BUILDING.md](docs/BUILDING.md).

```sh
cargo run --release -p bolttext -- README.md
cargo test
```

How the program is put together, and why it is fast: [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).

## Before you open a pull request

```sh
cargo fmt --all --check
cargo clippy --all-targets -- -D warnings
cargo test
```

- One pull request holds one change. Its title says what is different for the person who uses BoltText.
- A fix comes with a test that fails without it. `crates/app/src/tests.rs` presses real keys in a window that is drawn nowhere.
- New words of the interface stand in both languages: `t("Save", "Сохранить")`. If you do not speak Russian, write the English
  twice and say so.
- What people will notice gets a line under **Unreleased** in [CHANGELOG.md](CHANGELOG.md).
- If the window looks different, add pictures from before and after, light and dark. You need not take them by hand:

  ```sh
  bolttext --offscreen --data /tmp/empty --do steps.txt
  ```

  runs a script in a window nobody sees and takes pictures of it. The steps it knows are listed at the top of
  [drive.rs](crates/app/src/drive.rs).

Two promises hold for every change: a file is never altered beyond what the person typed, and nothing a person writes leaves
their computer. BoltText goes online only to ask for a newer version of itself.

By sending a change you agree that it is published under the [MIT License](LICENSE).
