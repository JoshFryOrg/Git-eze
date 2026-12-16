---
paths:
  - "src/avatar/**"
---

Touching author or remote pictures: read `rulebook/network-and-privacy.md` first.

- This is the app's only network of its own: public HTTPS images, no credentials, GitHub or Gravatar only.
- `no_avatars = true` must turn every request off; tests make no network calls.
