# Shared

What all the apps have in common.

- `assets/`: the icon, the Barlow font and the color themes. These are the master files. The macOS app uses the font from here, and the others keep their own copy in the format their toolkit needs, so change the master first and then update the copies.
- `documentation/`: what the platforms allow, and how to connect accounts. This applies to every app.
- `tests/`: checks that every engine schedules and posts the same way, against stand-ins for the platforms.
