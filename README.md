# Pytrain

Practice interview Python in a Rust terminal editor. With all adapters installed, Pytrain rotates through 83 distinct challenges across 17 areas. Build a solution, repair broken code, or find a counterexample. Drafts and progress stay in SQLite. Grading runs locally with your permissions, not in a sandbox.

**F3** favors unseen problems and rotates topics. The old output-only variants remain in **F2** as manual remixes. They do not count as new problems. After a day, an unaided review can contribute to a later skill stage. Each stage requires different problems.

Install stable Rust, a C compiler for bundled SQLite, and Python 3.10+ as `python`. Run `cargo run --locked` from the project root. For the optional FastAPI and Azure SDK drills, first install the local fixtures (no cloud account needed):

```sh
python -m venv .venv
python -m pip --python .venv install -r requirements.txt
```

**F1** or **Esc > K** opens an offline cheat sheet for the current exercise. Use **PgUp/PgDn** to scroll and **Esc** to return to your code. Looking up a reference before solving marks the attempt as assisted, without revealing the solution.

**F2** browse or focus | **F3** next | **F4** details | **F5** run example | **F6** submit | **F7** hint, then reference | **F8** reveal or compare | **F9** switch `exercise.py` / `helpers.py` | **Ctrl+Q** save and quit.

**Ctrl+P** (or **Esc > P**) opens your Python API vocabulary. Select an API and press **Enter** to practice it. Automatic practice aims for 40% discovery, 25% recall, 20% combined techniques and 15% unrestricted problems, adjusting to available exercises and review needs. Interviews stay unrestricted.

**Correctness and API practice are separate.** If your solution passes but misses a required call, **Enter** starts a blank rewrite and **F3** skips it. On unrestricted problems, **W** starts a suggested rewrite when available. Use **F1** for the technique example. Only unaided first passes on new drills advance recall, combination and unprompted transfer.

API tracking starts with new **F6** submissions, not historical code or example runs. The local checker recognizes direct calls in both Python files, including aliases. It cannot prove that a call contributed to the answer or detect every indirect use. “Not yet observed” is not a failed grade.

**Esc** opens the dashboard (A), history (L), timed interview (I), and Copilot (C).

**F12** opens or resumes Copilot chat. Type a question and press **Enter** to send. **PgUp/PgDn** scroll the conversation; **Esc** returns to your editor. Before submission, chat shares the task and your messages, not your draft, and counts as assistance.

After **F6**, **F10** (or **Esc > E**) immediately asks why a submission failed. **Esc > C > R** requests a review. Chat uses the submitted code, first failing case if any, and recent conversation, never subsequent editor changes. Each submission has its own thread in history.

With a signed-in GitHub Copilot CLI, Pytrain can request new examples for unseen challenges using the task description. It checks them locally before use. Pytrain does not cap Copilot calls. **Esc > C > T** toggles offline mode. Set `offline = true` in `%APPDATA%\pytrain\settings.toml` for offline-only practice. Optional settings: `seed`, `interview_minutes`, `copilot` (executable path). `PYTRAIN_COPILOT` overrides the path. On Windows, `npm install --prefix target\coach-cli @github/copilot` provides a local alternative to the VS Code shim.

18 challenges use 216 adapted test cases from [Exercism problem specifications](https://github.com/exercism/problem-specifications/tree/2d081737e4914003f1b4c83781652c4b3fa0e3f5) ([MIT license](src/exercism/LICENSE)). They ship offline. Maintainers can refresh the pinned data with `python .\tools\import_exercism.py`.
