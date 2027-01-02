# Saving an export

Choose a file in the save dialog. Cancelling leaves the destination alone.
If an export fails while writing or syncing, the previous file remains in
place. The app needs permission to create a temporary file in the folder.

Desktop stages the bytes beside the destination. It refuses links, folders
and read-only files, then checks the destination again before replacing it.
When saving to a new name, it refuses a file created there during the write.
A successful replacement creates a new file at that name. Other hard links
still refer to the old file, and file metadata may change.

Avoid editing the destination from another program during a save. A change
after the final check can still be overwritten.
