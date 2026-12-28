# Goalkeeper replay review

## What to watch

- **Diving catch.** Follow the ball as the keeper lands and gets back to his feet. Both gloves should stay on it. The recorded ball track can return to the player's centre while he is still on his side. Once possession is confirmed, the viewer draws the ball between the gloves as the keeper brings it to his chest.
- **High cross and low pickup.** Look for a continuous bend at the elbow as the hands pass the face. The old shoulder rotation could flip when the arm pointed overhead. The new reach turns from a forward reference and bends around the elbow hinge.
- **Standing save and low dive.** The keeper loads the near knee and braces with the far leg on a standing reach. On a low dive the trailing leg follows the push. The supporting arm yields on landing. A palm, a fingertip save and a punch each have a different follow-through. The loose ball keeps its recorded trajectory.
- **Smother, spill and release.** Look for folded knees during the smother, a separate reach for a loose ball and a transfer to the throwing hand. The recorded outcome and release time still come from the match. Older recordings without keeper cues use the existing position-based fallback.

## Matched clips

The local review files are under `artifacts/keeper-replay/` at the repository root. They are excluded from source control.

- `goalkeeper.mp4` shows three plays in the release WebGL viewer at match speed, each followed by a closer half-speed replay. The stadium capture uses recorded match data with sample team names and kits.
- Open `review.html` beside its `clips/` directory for ten synchronized comparisons. The native preview uses simplified kits, ball and pitch to isolate the keeper from three angles. Eight examples use recorded plays. The standing parry and smother use controlled scenarios. Select a contact to pause on its nearest frame. The arrow keys step through 8.3 ms of play at a time.

The table shows the largest rotation of either shoulder or elbow in one frame at 60 fps, from 150 ms before contact to 400 ms after it. Each row compares the same play before and after the animation changes. The measurements come from joint rotations in the player rig.

| Play | Before | After |
| --- | ---: | ---: |
| Diving catch | 75.1° | 12.6° |
| Fingertip save | 101.2° | 32.2° |
| High cross | 156.6° | 24.7° |
| Low pickup | 177.6° | 19.6° |
| Standing catch | 119.0° | 16.9° |

## Repeat the checks

Run the keeper tests from `src/match`. They include exact contact and release frames, mirrored shots, hand clearance, takeoff, ground contact, pauses and seeks. The playback test compares 15 scenarios at 30, 60 and 120 fps at 0.25×, 0.5×, 1× and 2× speed.

```powershell
cargo test --locked --lib keeper_review
```

To render a fresh three-angle preview, point `MATCH_REPLAY` at a decompressed recording chunk and choose its keeper ID. The example uses the local diving catch. The capture test needs `ffmpeg` on the path.

```powershell
$env:MATCH_REPLAY = (Resolve-Path ../../artifacts/keeper-replay/CatchDivenet3.json).Path
$env:MATCH_PLAYER = "200"
$env:MATCH_REVIEW_DIR = (New-Item -ItemType Directory -Path "../../artifacts/keeper-replay/check-$(New-Guid)").FullName
cargo test --locked --release --lib capture_keeper_review -- --ignored --nocapture
```
