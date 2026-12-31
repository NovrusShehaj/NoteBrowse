# Self-hosted Ubuntu runner

> **NoteBrowse is a public repository.** Do not register a self-hosted runner
> for it: a fork pull request could execute code on the machine. The workflows
> keep fork pull requests on GitHub-hosted runners and `CI_RUNS_ON` is unset,
> but the intended use of this guide is a private fork (or if the repository
> becomes private again).

Ubuntu jobs in `.github/workflows/ci.yml` and the verify/Linux jobs in
`.github/workflows/release.yml` can run on a self-hosted Ubuntu runner instead
of GitHub-hosted minutes. This is intended for the private NoteBrowse
repository, where Actions minutes are limited or billing is unavailable.

The runner machine itself is set up with
[NovrusShehaj/ubuntu-actions-runner](https://github.com/NovrusShehaj/ubuntu-actions-runner),
which covers Ubuntu preparation, Docker, installing the runner, and registering
its systemd service. This page covers only the NoteBrowse-specific side.

## 1. Register the runner

On the Ubuntu machine, follow
[ubuntu-actions-runner](https://github.com/NovrusShehaj/ubuntu-actions-runner)
through `docs/04-install-and-register-runner.md` with:

- repository: `NovrusShehaj/NoteBrowse`
- label: `notebrowse-ubuntu`
- install directory: `~/actions-runner/NoteBrowse`

The commands, from a checkout of the runner repository, are:

```bash
git clone https://github.com/NovrusShehaj/ubuntu-actions-runner.git
cd ubuntu-actions-runner

scripts/install-runner.sh ~/actions-runner/NoteBrowse
sudo ~/actions-runner/NoteBrowse/bin/installdependencies.sh
```

Run the registration step **yourself, in your own terminal** as the runner user
(not root); it needs your sudo password and fetches a short-lived registration
token from the GitHub CLI (or prompts for one with hidden input):

```bash
scripts/register-runner.sh ~/actions-runner/NoteBrowse NovrusShehaj/NoteBrowse notebrowse-ubuntu
```

Confirm the runner is listed as **Idle** under **Settings → Actions → Runners**
with the label `notebrowse-ubuntu`.

## 2. One-time host dependencies

On GitHub-hosted runners the workflows install Linux system packages with
`sudo`. On a self-hosted runner they only **check** those packages and fail
with a reminder if they are missing, so no job stalls on a sudo password
prompt. Install them once on the runner machine:

```bash
sudo apt-get update
sudo apt-get install -y libwebkit2gtk-4.1-dev libappindicator3-dev librsvg2-dev patchelf libglib2.0-dev pkg-config
```

Install Playwright's browser system libraries once as well (the workflow
downloads the browser binaries themselves):

```bash
git clone https://github.com/NovrusShehaj/NoteBrowse.git ~/NoteBrowse
cd ~/NoteBrowse
pnpm install --frozen-lockfile
pnpm --filter @notebrowse/desktop exec playwright install-deps chromium webkit
```

## 3. Point workflows at the runner

Workflows select the runner through a repository variable:

```yaml
runs-on: ${{ vars.CI_RUNS_ON || 'ubuntu-latest' }}
```

Set it to the runner label:

```bash
gh variable set CI_RUNS_ON --body notebrowse-ubuntu --repo NovrusShehaj/NoteBrowse
```

Or use **Settings → Secrets and variables → Actions → Variables**. With the
variable set:

- Ubuntu jobs in CI (`frontend`, the Ubuntu entry of the `rust` and `build`
  matrices, `browser-suite`, and `supply-chain`) run on `notebrowse-ubuntu`.
- The `rust` and `build` matrices shrink to Ubuntu only by default, so no
  GitHub-hosted jobs are requested while billing is unavailable. Set
  `CI_FULL_MATRIX=true` to keep the macOS and Windows entries (those still use
  GitHub-hosted minutes).
- The release workflow's `verify` job, `Create draft release` job, Linux
  bundle entry, and `SHA256SUMS` job run on the runner; the macOS and Windows
  bundles remain on GitHub-hosted runners. The draft-release and checksums jobs
  use the GitHub CLI (`gh`) to create the draft, download its assets, and
  upload `SHA256SUMS`. GitHub-hosted runners include `gh`; install it on the
  self-hosted machine if it is missing.
- Pull requests from forks always stay on GitHub-hosted runners (guarded in the
  `runs-on` expressions).

Without the variable, every job uses GitHub-hosted `ubuntu-latest` as before.
To switch back:

```bash
gh variable delete CI_RUNS_ON --repo NovrusShehaj/NoteBrowse
```

## 4. Verify

Open a pull request or manually dispatch CI:

```bash
gh workflow run CI --ref main --repo NovrusShehaj/NoteBrowse
```

If the runner is not online yet the job waits in the queue. Once it picks the
job up, the **Set up job** log shows the runner name, and on the machine
`journalctl -u 'actions.runner.*' -f` prints `Running job: ...`.

If the job stays at "Waiting for a runner to pick up this job", confirm the
runner service is active and its label matches `vars.CI_RUNS_ON` exactly. See
[ubuntu-actions-runner troubleshooting](https://github.com/NovrusShehaj/ubuntu-actions-runner/blob/main/docs/08-troubleshooting.md).

## Security

Read the runner repository's
[security guidance](https://github.com/NovrusShehaj/ubuntu-actions-runner/blob/main/docs/07-security.md)
before registering it. In particular:

- **Never use a self-hosted runner for a public repository.** A pull request
  from a fork can run arbitrary code on the machine. NoteBrowse's workflow
  expressions keep fork pull requests on GitHub-hosted runners, but keeping the
  repository private while the runner is registered is what actually restricts
  who can trigger a job.
- Treat the runner user as root-equivalent (Docker access); use a dedicated
  machine or VM.
- Never commit registration tokens, hostnames, or machine-specific notes here.
