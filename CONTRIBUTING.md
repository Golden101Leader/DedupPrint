# Contributing to DedupPrint

Contributions are welcome!

1. Fork the repository and create a feature branch.
2. Keep changes compatible with both `x86_64-pc-windows-gnu` and `x86_64-pc-windows-msvc` targets.
3. Maintain bilingual Arabic/English support for any new UI text, status messages, or event logs (`crate::log::add_bi`).
4. Ensure `cargo build --release` completes with zero errors and zero warnings.
5. Open a Pull Request describing your changes and how you tested them.

By contributing, you agree that your contributions will be licensed under the Apache License, Version 2.0.
