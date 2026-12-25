Lapse for Windows (test version)

Lapse asks how long to keep each new download, then moves it to the Recycle Bin.

START
1. Extract the whole zip to a folder that you keep, such as Documents.
   Lapse does not work from inside the zip or from the Temp folder.
2. Open Lapse.exe. Windows may warn you, because this version is not signed.
   Choose "More info", then "Run anyway".
3. Choose "Watch Downloads". From now on, Lapse asks about each new file in
   your Downloads folder. Files that are already there are not touched.
   To watch other folders too, choose "Add folders" in Settings.

You can close the window. lapse-agent.exe keeps waiting in the background and
starts again when you sign in.

A file moves to the Recycle Bin when its time is up, without asking again.
Turn on "Remind me before a file expires" in Settings if you want a reminder.

MOVE, UPDATE OR REMOVE
1. In Lapse, open Settings and choose "Stop watching".
2. Close Lapse. Then move, replace or delete its folder.
3. If you moved or replaced it, open Lapse and choose "Watch Downloads"
   or "Start watching" again.
Lapse keeps its data in %LOCALAPPDATA%\Lapse. Delete that folder to remove
everything.

PROBLEMS
Look at %LOCALAPPDATA%\Lapse\lapse.log.
If the window stays empty on Windows 10, install "WebView2 Runtime" from
Microsoft.
