# Discko for Spicetify

The Discko room, inside the Spotify desktop app. It needs [Spicetify](https://spicetify.app).

![Discko](https://raw.githubusercontent.com/yagodaoud/Discko/main/docs/spicetify.jpg)

- The album spins on the turntable, and the tonearm follows the song.
- Synced lyrics on the wall. Click a line to jump to it.
- Your last albums on the shelf. Click one to play it.
- Morning, golden hour, night, rain, snow and city, or automatic by the time of day.
- Full screen. English and Portuguese.

**Install by hand:** copy `discko.js` to Spicetify's `Extensions` folder, then run `spicetify config extensions discko.js` and `spicetify apply`. A record button shows up in the player bar.

**Good to know:** Spicetify modifies the Spotify app, which Spotify doesn't support. The [Discko app](https://github.com/yagodaoud/Discko) doesn't modify anything.

**Privacy:** lyrics come from [LRCLIB](https://lrclib.net), which receives the song's title and first artist. The photos come from this repository, through jsDelivr. Your Spotify sign-in is never read. The shelf is kept on your computer.

**Test:** `node spicetify/test/run.mjs` opens it in a pretend Spotify, checks it and measures CPU and memory. It needs Google Chrome.
