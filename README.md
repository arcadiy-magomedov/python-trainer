# Pytrain

Practice interview Python in a Rust terminal editor. Choose from 25 base tasks and 250 variants across 17 areas with all adapters installed. Pytrain tracks first attempts, schedules reviews, and saves drafts and progress locally in SQLite. Grading runs on your machine with your permissions, not in a sandbox.

Install stable Rust, a C compiler for bundled SQLite, and Python 3.10+ as `python`. Run `cargo run --locked` from the project root. For the optional FastAPI and Azure SDK drills, first install the local fixtures (no cloud account needed):

```sh
python -m venv .venv
python -m pip --python .venv install -r requirements.txt
```

**F1** or **Esc > K** opens an offline cheat sheet for the current exercise. Use **PgUp/PgDn** to scroll and **Esc** to return to your code. Looking up a reference before solving marks the attempt as assisted, without revealing the solution.

**F2** browse or focus | **F3** next | **F4** details | **F5** run example | **F6** submit | **F7** hint, then reference | **F8** reveal or compare | **F9** switch `exercise.py` / `helpers.py` | **Ctrl+Q** save and quit.

**Esc** opens the dashboard (A), history (L), timed interview (I), and Copilot (C).

**F12** opens or resumes Copilot chat. Type a question and press **Enter** to send. **PgUp/PgDn** scroll the conversation; **Esc** returns to your editor. Before submission, chat shares the task and your messages, not your draft, and counts as assistance.

After **F6**, **F10** (or **Esc > E**) immediately asks why a submission failed. **Esc > C > R** requests a review. Chat uses the submitted code, first failing case if any, and recent conversation, never subsequent editor changes. Each submission has its own thread in history.

With a signed-in GitHub Copilot CLI, Pytrain automatically requests variations using skill labels. The default budget is 10 calls, not a spending cap; **Esc > C > B** resets it. Set `budget = 0` in `%APPDATA%\pytrain\settings.toml` for offline-only practice. Optional settings: `seed`, `interview_minutes`, `copilot` (executable path). `PYTRAIN_COPILOT` overrides the path. On Windows, `npm install --prefix target\coach-cli @github/copilot` provides a local alternative to the VS Code shim.
