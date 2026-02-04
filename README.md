# agent-cron

Per-project cron scheduler for Claude Code. Schedule Claude to run tasks on your projects automatically.

## Install

```bash
cargo build --release
cp target/release/agent-cron ~/.local/bin/
```

## Setup

```bash
# Add your Anthropic API key (choose one method)
agent-cron add-anthropic-key --from-infisical          # From Infisical
agent-cron add-anthropic-key --key sk-ant-api03-...    # Direct
```

## Quick Start

```bash
# One-time reminder in 30 minutes
agent-cron add --name "PR Review" --at 30m --prompt "Remind me to review PRs"

# Every 2 hours, check build
agent-cron add --name "Build Check" --every 2h --project . --prompt "Run cargo check"

# Daily standup at 9am (weekdays)
agent-cron add --name "Standup" --cron "0 9 * * 1-5" --project ~/myapp \
  --prompt "Review yesterday's commits and what's uncommitted"

# Start the daemon
agent-cron start
```

## Commands

| Command | Description |
|---------|-------------|
| `add` | Create a scheduled job |
| `list` | List all jobs |
| `show <id>` | Show job details |
| `run <id>` | Manually trigger a job |
| `enable/disable <id>` | Toggle job |
| `remove <id>` | Delete a job |
| `runs <id>` | View run history |
| `start/stop` | Control daemon |
| `status` | Show daemon and upcoming jobs |
| `chat` | Interactive Claude session for current project |

## Schedule Types

```bash
--cron "0 9 * * 1-5"     # Cron expression (9am weekdays)
--every 2h               # Interval (2h, 30m, 1d)
--at 30m                 # Relative time from now
--at 2024-01-15T16:00:00Z  # Absolute time
```

## Options

```bash
--project <path>    # Project directory (default: current)
--mode resume       # Continue existing Claude session
--mode isolated     # Fresh Claude instance (default)
--timeout 300       # Max execution time in seconds
--delete-after      # Remove job after successful run
--until-complete    # Run until agent outputs [TASK_COMPLETE]
--timezone America/Los_Angeles  # For cron expressions
```

## Files

```
~/.agent-cron/
├── config.yaml      # Global settings
├── jobs.json        # Job definitions
├── anthropic_key    # API key (chmod 600)
├── daemon.pid
└── runs/<job-id>/   # Execution logs
```

## Example: Daily Code Review

```bash
agent-cron add \
  --name "Daily Review" \
  --cron "0 18 * * 1-5" \
  --timezone "America/Los_Angeles" \
  --project ~/projects/myapp \
  --mode resume \
  --prompt "Review today's changes. Check for:
- Uncommitted work
- TODO comments added
- Test coverage gaps"
```

## Example: Self-Completing Task

Jobs with `--until-complete` run on schedule until the agent outputs `[TASK_COMPLETE]`:

```bash
agent-cron add \
  --name "Migration Monitor" \
  --every 30m \
  --until-complete \
  --project ~/projects/myapp \
  --prompt "Check the database migration status.
If migration is complete and all tests pass, output [TASK_COMPLETE].
Otherwise, report current progress."
```

The job will keep running every 30 minutes until Claude determines the task is done and outputs the completion marker.
