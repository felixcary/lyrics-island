# Lyrics Island: design direction

Transcribed from the owner's answers (2026-12-15). Fields left blank by the owner keep what the app already has.

- **Personality:** playful.
- **Typography:** chunky display headings, in the spirit of abode.space.
- **Palette:** the app icon's colours: sky blue, sunset orange/pink, palm green (owner left this open; kept from the icon).
- **Glass:** the app's own liquid-glass pill and card (kept from the app).
- **Dial:** ENERGY 3 (owner's choice) / RHYTHM 3 / MOTION 2 (agent-set to match energy 3; the owner did not choose these).
- **Videos and hero demo:** real app rendering with the owner's chosen songs (Never Lost, Great Is, Washed), chorus only. The hero loads those lyrics from LastWave at runtime; none are stored in the site; songs are credited in the footer.

Added by the owner later the same day:

- **Audience:** friendly for non-technical people. Plain words, no terminal commands up front.
- **Glass:** keep glassmorphism, with a fluid background behind it (the owner's choice; glass needs something moving behind it to read as glass, and liquid glass is the app's own look).
- **3D:** minimalist and enjoyable.
- **Downloads:** Windows, macOS and Linux each get their icon; the download section sits centred, floating.
- **Features:** only the most engaging few.
- **Hero demo:** looks and behaves like the Rust app (`desktop/app/src/ui/island.rs`): same glass, sizes, fonts, timings, resize band and drag. It loops forever (owner's choice, overriding antislop's no-endless-loop default); no background panel behind it.
- **Animation library:** GSAP. **Theme switch:** icons, Auto by default.
