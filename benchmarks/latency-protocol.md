# Latency protocol

This protocol measures key-to-screen latency.
It uses a phone slow-motion video.
The same rules as in `README.md` apply: same machine, power connected,
default configuration, same window size, OS default shell, no other
applications open.

## Equipment

- A phone that films slow motion at 240 fps or more.
- Record the phone model and the frame rate in `results.md`.

## Method

1. Open the terminal under test.
2. Open a shell prompt in it. Use the OS default shell.
3. Point the phone camera at the keyboard and the screen.
   Both must be visible in the video.
4. Start the recording.
5. Press one letter key, for example `a`.
6. Stop the recording.
7. Count the frames from the key press to the glyph on screen.
   The first frame is the frame where the key is fully down.
   The last frame is the frame where the glyph is fully visible.
8. Multiply the frame count by the frame time.
   The result is the latency in ms.
9. Take 20 samples. Record the median in `results.md`.
10. Repeat for each terminal on the same machine and OS.

## Resolution

At 240 fps, one frame is about 4 ms.
This is the resolution of the measurement.
A higher frame rate gives a better resolution.
