# Luma

A native launcher for rooted LG webOS TVs, inspired by Apple TV.

> [!NOTE]
> **Here from HACS?** This repository holds two things: Luma, the TV launcher this page
> describes, and **Luma for LG webOS**, its Home Assistant integration. HACS installs only the
> integration (`custom_components/luma`). It lets Home Assistant show a camera, such as a
> doorbell, in a corner of the TV over whatever is playing, and send notification toasts.
>
> The integration needs a TV that already runs Luma with **Settings → System → Home Assistant**
> turned on. After downloading it in HACS, restart Home Assistant, add **Luma for LG webOS** (it
> is usually discovered on its own) and type the code shown on the TV.
> To see what the popups look like, press **Show example camera card** or **Show example toast**
> on the TV's device page. Setup, actions and automation examples are in the
> [Home Assistant guide](home-assistant.md).
> The rest of this page is about the TV app.

https://github.com/user-attachments/assets/3d3564d9-5942-4aef-a726-0323f5e86a07

<details>
<summary>Screenshots</summary>

<table>
  <tr>
    <td width="50%" align="center">
      <img src="docs/home.png" alt="Luma native Home screen, desktop preview">
    </td>
    <td width="50%" align="center">
      <img src="docs/apps.png" alt="Luma native app library, desktop preview">
    </td>
  </tr>
  <tr>
    <td width="50%" align="center">
      <img src="docs/settings.png" alt="Luma native General settings, desktop preview">
    </td>
    <td width="50%" align="center">
      <img src="docs/inputs.png" alt="Luma native input settings, desktop preview">
    </td>
  </tr>
</table>

</details>

## Compatibility

> [!NOTE]
> Luma should start on any TV running webOS 4 or newer. The following configurations have been
> confirmed to work by the community. Home takeover support varies, as noted below:

<details>
<summary>webOS 4</summary>

| TV        | Model identifier | Takeover Support |
| --------- | ---------------- | ---------------- |
| LG C8     | `OLED??C8*`      | ❌               |
| LG C9     | `OLED65C97LA`    | Unknown          |
| LG UM7450 | `UM74507LA`      | ❌               |

</details>

<details>
<summary>webOS 5</summary>

| TV        | Model identifier | Takeover Support |
| --------- | ---------------- | ---------------- |
| LG UN7100 | `49UN71006LB`    | ✅               |

</details>

<details>
<summary>webOS 6</summary>

| TV        | Model identifier | Takeover Support |
| --------- | ---------------- | ---------------- |
| LG C1     | `OLED48C1KNB`    | ✅               |
| LG UP8000 | `86UP80009LA`    | Unknown          |

</details>

<details>
<summary>webOS 24</summary>

| TV    | Model identifier | Takeover Support |
| ----- | ---------------- | ---------------- |
| LG B2 | `OLED65B29LA`    | ✅               |

</details>

<details>
<summary>webOS 25</summary>

| TV        | Model identifier | Takeover Support |
| --------- | ---------------- | ---------------- |
| LG B5     | `OLED77B5PUA`    | ✅               |
| LG C2     | `OLED42C2PSA`    | ✅               |
| LG C2     | `OLED65C2*`      | Unknown          |
| LG C2     | `OLED77C2*`      | Unknown          |
| LG C4     | `OLED42C4*`      | ✅               |
| LG G3     | `OLED??G3*`      | Unknown          |
| LG NANO77 | `55NANO776RA`    | ✅               |
| LG QNED86 | `55QNED86T6A`    | Unknown          |
| LG UT8050 | `50UT8050*`      | ✅               |

</details>

<details>
<summary>webOS 26</summary>

| TV    | Model identifier      | Takeover Support |
| ----- | --------------------- | ---------------- |
| LG C2 | `OLED65C2PSA`         | ✅               |
| LG C3 | `OLED65C31LA`         | ✅               |
| LG C3 | `OLED65C36LC`         | ✅               |
| LG C5 | `OLED55C57LA`         | ✅               |
| LG C5 | `OLED55C5PSA`         | Unknown          |
| LG C6 | `OLED65C6*`           | Unknown          |
| LG C6 | `OLED77C6*`           | ✅               |
| LG G5 | `OLED83G5WUA.BUSYDJR` | ✅               |
| LG G5 | `OLED77G5WUA.DUSQLJR` | ✅               |

</details>

## Installation

### Homebrew Channel

Add this repository in Homebrew Channel → Settings → Repositories:

```text
https://luma.elischleifer.com/repo.json
```

This fork mirrors every published release to Cloudflare R2; see
[Release hosting](development.md#release-hosting-cloudflare-r2).

Once installed, Luma updates itself from **Settings → System → Check now**. To also get nightly
builds of `main`, set **Settings → System → Updates** to **Releases and nightlies**: Luma then
checks `https://luma.elischleifer.com/nightly/repo.json` as well and offers whichever is newer, so
it still moves on to the next release when one comes out.

### SSH

On your computer, replace `TV_IP`:

```sh
scp -O dist/com.ecklf.luma_2.38.0_arm.ipk root@TV_IP:/tmp/luma.ipk
ssh root@TV_IP
```

In the TV's root shell:

```sh
luna-send -i luna://com.webos.appInstallService/dev/install \
  '{"id":"com.ecklf.luma","ipkUrl":"/tmp/luma.ipk","subscribe":true}'
```

## Replacing LG Home

### Takeover Method

> [!NOTE]
> Takeover is supported on **webOS 5, 6, 25 and 26**.\
> The takeover does not delete LG Home: it remains underneath a temporary mount, which is cleared by
> a reboot. If Luma is uninstalled first, LG Home returns on reboot, but the separate takeover boot
> hook remains and logs an error because it can no longer find Luma. No TV reset is needed. For
> clean removal, disable takeover before uninstalling.

Install Luma and verify that it opens normally. Disable any Home-button mapping in
[LG Input Hook](https://github.com/Simon34545/lginputhook) (remove its Home-key action) and any
other Home replacement, then run in the TV's root SSH shell:

If you enabled Lumas autostart method earlier, disable it first:

```sh
APP=/media/developer/apps/usr/palm/applications/com.ecklf.luma
sh "$APP/autostart.sh" disable
```

To enable the takeover run:

```sh
APP=/media/developer/apps/usr/palm/applications/com.ecklf.luma
sh "$APP/home.sh" enable
```

To see the status or disable the home override use:

```sh
sh /var/lib/luma-home/home.sh status
sh /var/lib/luma-home/home.sh disable
```

`restore` is an alias for `disable`.

Boot log: `/var/lib/luma-home/boot.log`. See the
[development guide](development.md#optional-native-home-integration) for implementation details.

<details>
<summary>Method for webOS 5 / 6</summary>

On **webOS 5 and 6**, SAM cannot reread a mounted Home manifest, so `home.sh enable` instead
bind-mounts Luma's executable over LG's `/usr/bin/com.webos.app.home`. LG's Home manifest stays
in place and Luma registers with SAM itself, so the Home key brings the running Luma back instead
of restarting it. The commands and the cold-boot hook are the same.

</details>

<details>
<summary>Method for webOS 25 / 26</summary>

Mounts Luma over the system Home app and reapplies the mount at cold boot. The LG splash
shown before Luma's window opens is the wallpaper you selected in **Settings → Background**, staged
from the saved preferences at each boot. Normal app launches also use your selected wallpaper:
Luma updates the launch splash through Homebrew Channel's root service after loading or saving your
settings. Open Luma once after installing or updating so subsequent launches use your saved background.
LG Home's original files remain underneath, using the same approach as
[Glasshouse Home](https://github.com/rorygallagher2024/glasshouse/blob/main/server/lib/home-takeover.js).

</details>

### Autostart Method

Open Luma 25 seconds after a full cold boot. Run in the TV's root SSH shell:

```sh
sh /media/developer/apps/usr/palm/applications/com.ecklf.luma/autostart.sh enable
```

Use this when takeover is disabled. It launches Luma as a regular app and does not remap the Home button.

Disable before enabling takeover or uninstalling Luma:

```sh
sh /media/developer/apps/usr/palm/applications/com.ecklf.luma/autostart.sh disable
```

### LG Input Hook Method

You can use [LG Input Hook](https://repo.webosbrew.org/apps/org.webosbrew.inputhook/), configure an Execute action with this one-line command:

```sh
/usr/bin/luna-send -n 1 -w 5000 luna://com.webos.service.applicationmanager/launch '{"id":"com.ecklf.luma"}'
```

Test on a spare button first. Disable the mapping in Input Hook to restore normal Home behavior.

## Features

### Backgrounds

Open **Settings → Background → Upload**, then scan the QR code or open the shown
address on a phone or computer on the same network. Choose a JPEG, PNG or WebP and adjust
its 16:9 crop before choosing **Save to TV**.

The upload link works only while its TV dialog is open and focused.

Enable **Rotation** beside **Upload** to cycle through backgrounds on each Luma restart and every
15 minutes with a slow cross-fade. Rotation is off by default and leaves your manually chosen
LG splash unchanged.

Toggle **Gradient** beside **Rotation** to turn background shading on or off. It defaults to On
and remembers your choice. Older uploads without an unshaded copy keep their full-resolution
shaded image. This does not change LG's launch splash.

### Search: movies and shows

The **Search** tab, left of **Home**, finds movies and shows and where they stream on your TV's
apps. It needs a Movie of the Night key (see [streaming search keys](home-assistant.md#streaming-search-keys),
or **Settings → System → Streaming search keys**); a TMDB token puts well-known US titles first.

Opening the tab turns it into the search field and brings up the keyboard. After three letters
and a short pause, results appear as posters, two rows of eight on screen. Above them, a few
lines describe the selected title: year, US rating (PG-13, TV-14), length or seasons, genres,
review scores, the app on your TV that carries it with what it costs there (included, or rent
or buy with the price), and what it is about. Each poster is marked in its corner: a check when one of your TV's apps includes the title, or
**$** when it is a rental or purchase there. Titles on none of your TV's apps have no mark and
are dimmed at the end; that includes titles only on a paid add-on channel inside another app
(Shout! TV on Prime Video), which Luma does not count.

An optional MDBList key adds review scores: the Rotten Tomatoes critics score (tomato, red when
fresh at 60% or more) and audience score (popcorn), and the IMDb rating (star). One MDBList
request covers a whole search, and its free 1,000 requests a day are plenty.

Press **Down** from the field to reach the results and **OK** to open the selected title in its
app; **OK** on the field brings the keyboard back, and **Back** returns to the field, then Home.
Apple TV and Prime Video open straight to the title; other apps may open on their home screen
instead until their links are confirmed on a TV. Luma's own **Criterion Channel** screen counts
as one of your apps here: the Channel has no LG app, so a title it carries opens on Luma's page
for it, with Play. Because Movie of the Night knows only part of the Channel's catalogue, Luma
also asks the Channel itself what it has for your search. Replies and posters are cached beside the preferences, so repeating a search
makes no API calls and downloads nothing. The **Apps** page's search box still finds apps.

### Recent app switching

Press **Back** on Home, or hold **Back** for 0.6 seconds from any page, to open Recent apps.

- **Left / Right**, the pointer, or the scroll wheel browses recent apps and inputs.
- **OK** or a pointer click opens the selected app or input.
- **Up** closes the selected app and removes its card.
- **Back** dismisses the switcher and restores the previous page and focus.

These shortcuts work while Luma is focused. From another app, return to Luma first.

### Shortcut tiles

Shortcut tiles sit on Home like apps but send a web request when selected, for example to a Home
Assistant webhook. Open **Settings → Widgets → Shortcuts → Configure** and scan
the QR code.

### Home Assistant camera overlays

Show a camera, such as a UniFi Protect doorbell, in a corner of the screen over whatever is
playing, with the option to pause the show until it closes, plus notification toasts. Turn on
**Settings → System → Home Assistant** and scan the QR code with your phone: it opens HACS on
your Home Assistant with the `luma` integration ready to install. Home Assistant then finds the TV
and asks for the code shown on it. Once paired, a **Cameras** app appears among your apps and
shows every Home Assistant camera in a full-screen grid. See [Home Assistant](home-assistant.md).

### Criterion Channel

The Criterion Channel has no LG app. Luma's **Criterion Channel** tile shows films on the
Channel as the Channel itself lays them out, read from its public pages twice a day without
signing in:

- The feature across the top, with what the Channel says about it.
- Its rows in their own shapes: stills (Popular Movies, films leaving this month, Neonoir),
  posters (Fresh from Theaters), Criterion Collection edition covers, and square Browse tiles
  (Newly Added, Leaving Soon, Shorts).
- Collections, categories and browse pages as cards, with how many films they hold. OK opens
  one as a page of its own rows under its name and description; Back returns to its card. A row
  drawn from a larger category ends with **See more**, which opens all of it.
- A row for every collection the Channel currently features, such as a director's or a star's
  films.
- Series among the films, such as _The Prisoner_, _Shoah_ and _Neon Genesis Evangelion_. OK
  opens the series' page, which lists its episodes as the Channel titles them ("S1 E1 ·
  Arrival") with how long each runs. OK on one opens it in the Channel's player, as **Play**
  does with the first.

Extras and trailers are not listed. If the Channel's pages cannot be read and a TMDB
token is stored, the rows are TMDB's instead: Popular, Top Rated, Recently Released and a row
per genre. The
focus moves down into the rows on screen, and the rows glide only when it would leave the
screen. OK opens the film's page: its still across the screen, director, year, running time,
genres, synopsis and cast (from the film's Channel page, or TMDB for films it listed), and
**Play**. A series' page says how many episodes it holds instead of a running time, and lists
them under **Play**.

**Search**, in the header (Up from the first row), finds films anywhere on the Channel, not only
in the rows, by title, director or actor. Results follow each letter typed, a row for each kind:
films whose title matches (titles that start with what you typed first, then the most popular),
then a row for each director and actor whose name matches ("Directed by Akira Kurosawa", "With
Toshirō Mifune"), those with the most films on the Channel first. Accents, punctuation and
spacing don't matter ("toshiro" finds Toshirō Mifune), and a film's original title counts too
("parapluies" finds _The Umbrellas of Cherbourg_). A title named in full comes before longer
ones that begin with it. TMDB's catalog lists films only and the Channel's rows carry a
handful of its series, so once typing pauses Luma also asks the Channel's own search and lists
what it finds beside them: that is what reaches a series such as _The Prisoner_, which the
Channel carries but links from none of its rows, categories or collections. Those replies are
kept for an hour and shared with the **Search** tab. Back returns from the results to the field,
and again to the rows as you left them. Search reads the Channel's whole catalog from TMDB
(about 3,000 films) at most once a day, so typing costs no metered calls; without a TMDB token
it covers only the titles of the films in the rows. Directors and actors come from each film's
TMDB credits, read once per film in the background; the films read so far are searchable
meanwhile, and a run cut short carries on the next time the screen is opened. Play opens the film in a small player app that Luma installs the first time it is
needed: the Channel's web player, full screen, with the remote's play, pause and skip keys. Back
returns to the film's page, and again to the grid. While the film loads, a black screen with the Channel's mark hides its web pages; it
lifts when the film plays, or after 20 seconds, or when the Channel needs you to sign in by hand.

The rows come from TMDB's streaming data when a TMDB token is stored (see
[Search: movies and shows](#search-movies-and-shows)),
refreshed twice a day. Playing one of those films asks Movie of the Night once for its page on the
Channel; without a Movie of the Night key, or when it does not know the film, the player opens
the Channel's search for the title. Without a TMDB token, the rows are read from the Channel's
public home page instead, so a redesign of that page can empty the grid until Luma is updated.

Once signed in, the player stays signed in. Luma keeps the Channel's sign-in (its cookies) in a
private file and gives it back to the player before each film when the player's own copy is
missing or older. Every three days it uses the sign-in once in the background, which keeps it
from running out (the Channel's lasts 30 days from its last use). Home Assistant keeps a copy and
restores it after a reset. The first sign-in can come from any of: the TV's Web Browser, if you
signed in to the Channel there; the account kept in Home Assistant (see
[Criterion Channel account](home-assistant.md#criterion-channel-account)), which the player types
in for you; or signing in with the remote. A wrong password is tried at most twice an hour, so it
cannot get the account blocked.

## Development

### Setup & Building

From the repository root, with Nix flakes enabled:

```sh
nix develop
pnpm install --frozen-lockfile
pnpm sdk
export WEBOS_NDK="$PWD/.build/toolchain/arm-webos-linux-gnueabi_sdk-buildroot"
pnpm run package
```

The first native runtime preparation also downloads a
checksum-pinned SDL-webOS library; both downloads are cached under `.build/`.

Output:

```text
dist/com.ecklf.luma_2.38.0_arm.ipk
dist/sha256sums
dist/repo.json
dist/app-icon-large.png
```

Open [webOS Dev Manager](https://github.com/webosbrew/dev-manager-desktop), connect to the TV's
IP on port **22** as **root**, and install the IPK. Open **Luma** from the TV menu. Homebrew
Channel must be elevated; on webOS 26 use **0.8.0-rc1 or newer** for its `lunabus.query` mapping.

The native package uses **`com.ecklf.luma`** and installs separately from the old
`com.luma.launcher` web app and the former `com.luma.launcher.native` / `com.luma.native` prototypes. Native preferences
are local JSON files and are separate for each installation; browser preferences are not migrated.
Homebrew Channel treats this ID as a separate app rather than an update to the old launcher.

Wait for installation success; Ctrl+C closes an ongoing subscription. Fully close and reopen
Luma after updating. The [development guide](development.md#tv-startup-diagnostics) has a jailed
launch command that exposes errors hidden by the normal menu launch.

## Preview

```sh
nix develop
pnpm install --frozen-lockfile
pnpm assets
pnpm dev
```

The desktop preview uses sample inventory and never calls TV services. To manually exercise a
longer app grid:

```sh
pnpm dev --test-extra-apps 120
```

Preview preferences are separate from normal preferences. See [development.md](development.md)
for controls, vector rendering, diagnostics, tests and the source layout.

Merging does not publish: run the **Release** workflow from the Actions tab to ship what has
merged. It releases the next minor version by default, or a major version when chosen.
See [Releases](development.md#releases) for the workflow and repository setup.

## License

Luma is licensed under MIT.\
Luma is not affiliated with LG, Apple, or any other brands shown in its UI.
