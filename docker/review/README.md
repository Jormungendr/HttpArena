# The review agent

`/review` on a pull request starts `.github/workflows/review.yml`, which runs `run.sh` on the review
runner. It builds the image in this directory and starts two containers:

- **the agent**: Claude Code with `system-prompt.md`, the bundle of the pull request's files
  (read-only) and the rules from `https://http-arena.com/mcp`. It has internet access, to read
  framework sources, and no secret.
- **the proxy**: nginx, which holds the Claude token and passes on model requests only.

The agent answers in the form of `schema.json`. `scripts/pr_process.py comment` computes the verdict
from the findings and posts it.

## The runner

A Linux machine with Docker, `git`, `tar` and a user in the `docker` group.

- **Register it with `--no-default-labels --labels review`.** The benchmark and gateway validation
  jobs run on `self-hosted`, and would take a runner with that label.
- **Register it with `--ephemeral`**, by a service that registers it anew after each job. A pull
  request from a fork can bring a workflow of its own that asks for this runner, and then nothing
  it leaves behind is there for the next review. For the same reason keep nothing of value on the
  machine.
- **Keep it away from private networks.** Containers reach what the machine reaches. If it stands in
  a network with other machines, block the private ranges for containers (Docker's `DOCKER-USER`
  chain), and the cloud's metadata address.

## The token

`claude setup-token` makes a long-lived token for a Claude subscription, whose usage limits the reviews
then share. It is the secret `CLAUDE_CODE_OAUTH_TOKEN` of a GitHub environment named `review`, whose
deployment branches are limited to `main`, and is not kept on the machine:

```bash
claude setup-token
gh secret set CLAUDE_CODE_OAUTH_TOKEN --env review --repo http-arena/HttpArena   # asks for the token
```

## By hand

```bash
export GITHUB_REPOSITORY=http-arena/HttpArena PR_NUMBER=1234 CLAUDE_CODE_OAUTH_TOKEN=...
python3 scripts/pr_process.py bundle /tmp/review/bundle      # needs gh; comments if there is nothing to review
bash docker/review/run.sh /tmp/review/bundle /tmp/review/result.json
jq .structured_output /tmp/review/result.json
```
