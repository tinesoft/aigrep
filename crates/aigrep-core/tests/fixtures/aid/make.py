#!/usr/bin/env python3
"""Writes the synthetic Aider fixture home (see README). Run: python3 make.py home"""
import os
import sys

home = sys.argv[1]


def write(rel, text, crlf=False):
    path = os.path.join(home, rel)
    os.makedirs(os.path.dirname(path), exist_ok=True)
    data = text.replace("\n", "\r\n") if crlf else text
    with open(path, "wb") as f:
        f.write(data.encode("utf-8"))


def br(lines):
    """Aider's markdown hard break: every logged line ends in two spaces."""
    return "".join(line + "  \n" for line in lines)


def prelude(model, weak="gpt-4o-mini"):
    return br([
        "> /home/dev/.local/bin/aider --model " + model,
        "> Aider v0.86.2",
        "> Main model: " + model + " with diff edit format, infinite output",
        "> Weak model: " + weak,
        "> Git repo: .git with 42 files",
        "> Repo-map: using 4096 tokens, auto refresh",
    ])


shop = ""
# 1. An empty session: aider wrote a header, then fell back and wrote a second one.
shop += "\n# aider chat started at 2026-11-02 09:15:00\n\n"
shop += "\n# aider chat started at 2026-11-02 09:15:00\n\n"
shop += prelude("claude-sonnet-4-5")
shop += br(["> Added src/app.py to the chat."])
shop += "\n" + br([
    "#### The checkout total is off by a cent when a coupon applies.",
    "#### Can you fix the rounding?",
]) + "\n"
shop += """I'll round once, after the coupon is applied. Here is the change:

src/app.py
```python
<<<<<<< SEARCH
    total = round(price, 2) - coupon
=======
    total = round(price - coupon, 2)
>>>>>>> REPLACE
```

A quick check of the helper:

```python
def cents(x):
    return int(round(x * 100))
```

"""
shop += br([
    "> Tokens: 2.1k sent, 180 received. Cost: $0.01 message, $0.01 session.",
    "> Applied edit to src/app.py",
    "> Commit abc1234 fix: round the checkout total after the coupon",
])
shop += "\n" + br(["#### /run cargo test"]) + "\n"
shop += br([
    "> Add 12 lines of output to the chat? (Y)es/(N)o [Yes]: y",
    "> Added 12 lines of output to the chat.",
])
shop += "\nThe tests pass now. Run the linter too:\n\n```bash\nmake lint\n```\n\n"
shop += br([
    "> Run shell command? (Y)es/(N)o [Yes]: y",
    "> Running make lint",
])
shop += "\n" + br(["#### !git status"]) + "\n"

# 2. A header whose time is invalid: reported, skipped.
shop += "\n# aider chat started at 2026-13-40 25:00:00\n\n"
shop += "\n" + br(["#### lost prompt"]) + "\n"

# 3. A session that switches to ask mode (announcements repeated with a new model).
shop += "\n# aider chat started at 2026-11-05 14:30:12\n\n"
shop += prelude("gpt-4.1")
shop += "\n" + br(["#### /chat-mode ask"]) + "\n"
shop += br([
    "> Aider v0.86.2",
    "> Main model: o3 with ask edit format",
    "> Weak model: gpt-4o-mini",
])
shop += "\n" + br(["#### why is the checkout page slow?"]) + "\n"
shop += """The page loads every product one query at a time. A comment in the loop says why:

```python
# Not a header: fetch each product
for id in ids:
    load(id)
```

#### Not a user line either? Aider's own reader treats it as one, so do we.

Batch the queries instead:

```diff
-for id in ids:
-    load(id)
+load_many(ids)
```

"""
shop += "\n" + br(["####"]) + "\n"

# 4. The session being written right now: the last line has no newline yet.
shop += "\n# aider chat started at 2026-11-07 18:00:00\n\n"
shop += prelude("claude-sonnet-4-5")
shop += "\n" + br(["#### add a test for the coupon rounding"]) + "\n"
shop += "Added `test_coupon_rounding` to tests/test_app.py.\n\nThe fix is"
write("code/shop/.aider.chat.history.md", shop)

# A store written by aider on native Windows: CRLF, plus a stray line before the first header.
notes = "stray text pasted at the top\n"
notes += "\n# aider chat started at 2026-10-20 08:05:09\n\n"
notes += prelude("deepseek/deepseek-chat")
notes += "\n" + br(["#### summarise the meeting notes in notes.md"]) + "\n"
notes += "Three decisions: ship Friday, freeze the API, hire a tester.\n\n"
write("code/clients/acme/notes/.aider.chat.history.md", notes, crlf=True)

# Not an Aider history at all: reported as an unknown schema.
write("code/scratch/.aider.chat.history.md", "just some notes, no session header\n")

# In a hidden folder: never walked.
write(".cache/old/.aider.chat.history.md",
      "\n# aider chat started at 2026-01-01 00:00:00\n\n#### hidden prompt  \n\nhidden reply\n")
