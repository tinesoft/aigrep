# 15: Redact the language and the path of code messages in exports

**What to build:** no export holds a secret from the line that opens a code block, or from its file path. Found by the review of ticket 14; reproduced.

See the [spec](../spec.md), "Rebuilds".

**Blocked by:** 14

**Status:** resolved

- [x] Every redacted export redacts a code message's language and file path; an export of revealed secrets still shows them
- [x] The export before a rebuild leaves a fenced block in a list as it is, where it could add a line that hid the next message's heading
- [x] Tests

## Comments

- The language is all of the line that opened the block, so `` ```export GH=ghp_… `` put a token there. The release v1.0.2 has the same fault in its ordinary export.
- The line that closes an open block was compared with commonmark.js by the reviewer, on 60,000 random messages of odd
  lists, quotes and fences. With no line added, 28,610 hid the next heading; now 284 do, 46 of them because of the added
  line (`- item`, `- - -`, an indented fence, then a longer one). The text is in the file all the same.
- The Index still holds both values as the store gives them: ticket 16.
