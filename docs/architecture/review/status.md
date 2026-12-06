# Architecture review: status

Newest first.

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
