# Color transform

[The upstream Tony McMapface table](https://github.com/h3r2tic/tony-mc-mapface/tree/909e51c8a74251fd828770248476cb084081e08c) is by Tomasz Stachowiak, distributed here under the [MIT license](LICENSE-MIT).

The source DDS has SHA-256 `a492a9f4dd981e05ff5f1edbf6775ac26b8c8bbeaaecc8b48207873bf46dbdf0`. Its 48 × 48 × 48 packed RGB9E5 values match the reference viewer's decoded color table byte for byte. The renderer reads the embedded DDS payload after its 148-byte header. No texture decoder or external download is required.
