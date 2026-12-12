# Listen to live Mixer edits on Windows or Linux

Use the `live-mixer-device-project` artifact from **AudioClip acoustic
correctness**, the matching packaged Blue build, and stock double-precision
Csound 7 with its audio plugins. Extract the artifact to a writable directory.
Close other Blue windows so the specified output is free. Open a terminal in
the extracted directory and use the command below. The launcher uses Blue's
bundled runtime. Each invocation creates a `trial-*` folder containing its
own application profile and a working copy of the project, stem and effect.

### Windows PowerShell

```powershell
$blue = "$env:LOCALAPPDATA\Programs\Blue\Blue.exe"
$launcher = Join-Path $PWD 'launch-mixer.cjs'
$previous = $env:ELECTRON_RUN_AS_NODE
$env:ELECTRON_RUN_AS_NODE = '1'
try {
    Start-Process -FilePath $blue -ArgumentList ('"{0}" score interactive' -f $launcher) -NoNewWindow -Wait
} finally {
    $env:ELECTRON_RUN_AS_NODE = $previous
}
```

Set `$blue` to your installed `Blue.exe` if you chose a different location.

### Linux shell

```sh
blue=$(command -v blue)
ELECTRON_RUN_AS_NODE=1 "$blue" ./launch-mixer.cjs score interactive "$blue"
```

For an AppImage, set `blue` to the absolute path of the executable AppImage.
If Node.js is already installed, it can run the launcher on either platform.

```sh
node launch-mixer.cjs score interactive "/absolute/path/to/Blue"
```

### Listen and edit

1. In the launched Blue window use **File → Open** to open the trial's
   `project/fixture.blue`. Leave `stem.wav` beside it. In **File → Settings →
   Realtime Render**, run **Check Engine and Csound** and select your real
   output in **Audio Out**. **Rescan Audio Devices** refreshes the backend's
   device list. Apply the settings. Note the named output and Csound version.
2. Before playing, use **Tools → Effects Library → Actions → Import XML…**
   to import the trial's `project/cold-crossfeed.xml`. Copy **Cold crossfeed**
   from the Effects Library. Open the Mixer and locate the Pre and Post chains
   so that the edits are easy to make during the short Score.
3. Start **Play** and listen for two seconds before the first edit. On
   Orchestra strip **1**, use **Push Down** on **Delay 2.3** in Post to move
   it across the Send to **Shared Reverb**. Paste **Cold crossfeed** into
   **Master → Pre**. This chain starts empty.
4. Remove **Delay 1.1** from Orchestra strip **1 → Pre**, use **Edit → Undo**
   before the 10-second tail expires, and use **Edit → Redo**. Let playback
   continue through the final tail if the transport permits. Listen for the
   reverb and other notes continuing through each edit. Note any click,
   silence, doubled audio, device reopen, warning or unexpected change.
5. Stop transport and close Blue normally to flush the captures. Keep the
   edited trial copy if you save. Fill in `listening.txt` in the trial folder.
   Send it with `run.json`, `blue.log`, `edits.jsonl`, `perform-cpu.json` and
   `master.bluemast`. Include any optional OS trace you collected. If Blue or
   the launcher reports a failed or incomplete run, include its available
   files and the message.

To hear the standalone Clip, replace `score` with `clips` and launch **Fill**
from the Clips panel. For simultaneous playback, use `shared`, start Play,
then launch **Fill** while Score plays. Record the mode Blue actually admits
and any unavailable message. For an Always On shared run, select **Always
On** under **Default Project Audio** before starting. `direct` in place of
`interactive` runs the stock baseline. Repeat the same transport and settings
and leave the original chain sounding throughout the direct pass.

### What the files establish

`edits.jsonl` records native edit outcomes and their effective Master frames.
`run.json` summarizes those receipts, the Master format, and the saved
Csound backend and output identifier when present. `dac` means default
output. `blue.log` can also show the device and buffer the backend reported at
startup. `perform-cpu.json` records performing-thread CPU time over native
frames 24,576–73,728. `master.bluemast` is the native stereo PCM before device
conversion. Record what you heard separately in `listening.txt`.

Full device timing acceptance also needs matched repeated direct and
interactive runs, actual device callback timestamps and deadlines, underrun
counts, and frame anchors to Master. The listening pass and these application
captures leave that timing check open.

- **Windows:** If Windows Performance Recorder has the **Audio glitches**
  profile, record a File-mode trace across playback and the five edits, and
  save the `.etl` beside the trial. WPR output documents the available audio
  events. Keep it with the matching Master capture. [Microsoft's WPR profiles](https://learn.microsoft.com/en-us/windows-hardware/test/wpt/built-in-recording-profiles)
- **Linux with PipeWire:** If Blue's output is routed through PipeWire, run
  `pw-top -b > pw-top.txt` in another terminal before Play. Stop it with
  Ctrl+C after playback and include the file. The matching output node's
  `ID`, `QUANT`, `RATE` and `ERR` provide device-graph and xrun diagnostics.
  Batch samples leave per-callback timing and native-frame alignment open.
  [PipeWire pw-top manual](https://docs.pipewire.org/page_man_pw-top_1.html)
