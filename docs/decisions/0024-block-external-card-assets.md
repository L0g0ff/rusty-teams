---
status: proposed
date: 2026-11-29
---

# ADR 0024: Block external card assets by default

## Context

Opening a conversation should not send a request to a server chosen by a card sender. Blocking all images would also hide Teams app artwork and would be too broad for attachments.

## Decision

Automatically load card images, backgrounds, posters and bot/action icons only from the known Teams HTTPS CDNs. Use anonymous requests with no redirects. Apply this at the card-asset fetch boundary, not to all images.

## Consequences

Third-party artwork, including YouTube posters, is replaced by existing placeholders, glyphs or initials. Card actions and media links still work when clicked. Teams attachments, GIFs and stickers keep their existing download paths.
