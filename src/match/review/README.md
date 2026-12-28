# Replay comparison

The [broadcast pace review](broadcast.md) compares footwork, camera movement and real-time playback on a fresh match.

The [player animation review](animations.md) covers foot placement, first touches, shooting, challenges and runs off the ball.

The [goalkeeper review](keepers.md) follows the ball from the first reach through contact, landing, recovery and release.

The [goal netting review](netting.md) compares the weave and motion at both goals, replay behaviour and desktop performance.

The [natural turf review](turf.md) compares grass at playing distance, wear at both goals, paused pans and desktop performance.

The [movement and pitch review](realism.md) covers matched camera views, player and ball traces, and desktop timings for the December 16 viewer changes.

The [desktop results](results.md) and [original measurements](reference.md) cover the page and worker paths. The original captures and timing data are stored locally under `artifacts/replace-bevy-replay-renderer`. The browser automation used for these measurements is no longer included.

## Verify the embedded viewer

Run these commands from the repository root with viewer staging enabled. The first test builds an isolated release. The second renders the match page and compares the compressed viewer files served by the web host with the staged files.

```powershell
$env:MATCH_REVIEW_DIR = (New-Item -ItemType Directory -Path "artifacts/review-$(New-Guid)").FullName
cargo test --locked -p match_viewer_build --lib stage_review_viewer -- --ignored --nocapture
cargo test --locked -p web --lib export_review_page -- --ignored --nocapture
```

## Build the standalone WebGL example

Use the same output directory to generate bindings under `example/`.

```powershell
Push-Location src/match
cargo build --target wasm32-unknown-unknown --release --example webgl --locked
Pop-Location
cargo test --locked -p match_viewer_build --lib bind_review_example -- --ignored --nocapture
```
