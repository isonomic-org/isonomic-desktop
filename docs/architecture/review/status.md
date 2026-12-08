# Architecture review: status

Newest first.

## 2026-12-06 · Third pass: the research repo's form; three more fixes

- **Rewritten:** `architecture.md` now has the form of the other architecture review in `isonomic-research` (read there, read-only: date, sources and limits up front; the architecture as built; findings F1 to F12 ranked by impact, each with evidence, impact and fix; an ordered action plan). It is meant to be copied as it stands to `desktop/architecture.md` in that repo.
- **New findings:** no `[profile.release]`, so the shipped window is built with the defaults (F3); library validation is off in the entitlements (F6); the kit file was readable by every account (F7); a link had no longest size (F5); the login agent's sync cannot simply move to a thread, because the launcher, the menu's tick and onboarding's switch read its result (F2).
- **Fixed** (also in `window/status.md`): the system's version program is no longer waited for before the window opens; the kit file is written for its owner only; a link over 4096 bytes names no app.
- **Corrected:** the recovery words arrive in the SDK's wrapper, which prints as redacted; the earlier text did not say so. What is typed back is still plain (F7).
- **Earlier row numbers.** Older status entries cite rows of the first form's table. Row 3 is now F2, 4 is F3, 5 is F1, 6 is F4, 7 and 8 are F8, 9 is done, 10 is F12, 11 is F5, 12 is F6, 13 is F7, 14, 17 and 19 are "Smaller items", 15 is F11, 16 is F10, 18 is F9. "Section 2.6" is F5 and F6.
- **Deviations unchanged.** This job could read `isonomic-research` but not write to it, and could post nothing: no pull request there, no issue filed. Steps 1 to 11 of the action plan are the issues to file; step 5's rule for apps is a request to the SDK.
- **Not measured:** nothing on the Intel Mac.

## 2026-12-06 · Second pass: rows 9 and most of 11 done

- **Fixed** (also in `window/status.md`): the window's size is written once a resize settles, in order, by rename (row 9); a link no app opens is no longer written whole to the log, and waiting links are capped (row 11, two of its three parts).
- **Looked at and left as issues:** row 13 (clearing the recovery words changes onboarding's confirm step, which compares what is typed with them) and row 10 (low impact).
- **Deviations unchanged.** This job too could work only in this checkout: `isonomic-research` is not beside it, so the document is still here and not a pull request there; no issue was filed, no pull request opened or merged, nothing pushed. Rows 3 to 8 and 10 to 19 of the table are the list to file.
- **Not measured:** nothing on the Intel Mac.

## 2026-12-05 · First review of the window, at main d37965a

- **Written:** `architecture.md` in this folder: the shape as built, findings by area (module boundaries, the engine link, identity and onboarding, model management, performance, security, testability) and 19 optimizations ranked by impact and effort.
- **Deviation: where it lives.** The review was asked for as the Desktop area's `architecture.md` in `isonomic-research`, as a pull request there. This job could only work in this checkout, and `isonomic-research` is not beside it, so its conventions were not read and the document is here instead. It still has to be copied there, in that repo's form, by a session that may write to it.
- **Deviation: no issues filed.** The larger optimizations were to become issues. This job could not post any; rows 3 to 19 of the table in `architecture.md` are the list to file.
- **Fixed with it** (also in `window/status.md`): the Mac's name is read off the foreground thread; the report sender refuses an address with a name before `@`.
- **Not measured:** nothing was timed on the Intel Mac. Rows 3 and 16 need it.
