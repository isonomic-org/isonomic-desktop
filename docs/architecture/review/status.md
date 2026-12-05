# Architecture review: status

Newest first.

## 2026-12-05 · First review of the window, at main d37965a

- **Written:** `architecture.md` in this folder: the shape as built, findings by area (module boundaries, the engine link, identity and onboarding, model management, performance, security, testability) and 19 optimizations ranked by impact and effort.
- **Deviation: where it lives.** The review was asked for as the Desktop area's `architecture.md` in `isonomic-research`, as a pull request there. This job could only work in this checkout, and `isonomic-research` is not beside it, so its conventions were not read and the document is here instead. It still has to be copied there, in that repo's form, by a session that may write to it.
- **Deviation: no issues filed.** The larger optimizations were to become issues. This job could not post any; rows 3 to 19 of the table in `architecture.md` are the list to file.
- **Fixed with it** (also in `window/status.md`): the Mac's name is read off the foreground thread; the report sender refuses an address with a name before `@`.
- **Not measured:** nothing was timed on the Intel Mac. Rows 3 and 16 need it.
