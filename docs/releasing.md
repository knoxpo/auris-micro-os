# Releasing

A release is two commands and a few clicks. The system and the `auris` command share one version, in
`Cargo.toml`. The [change log](../CHANGELOG.md) holds the text of each release.

```bash
scripts/release.sh prepare 0.1.0-preview.2   # the version and its text, as a pull request
scripts/release.sh publish                   # after the merge: the tag, and the release workflow
```

Both start from a clean, newest `main`. They check everything, show what they will do, and ask before
they change anything. If one stops halfway, start it again: it goes on from there. They never merge,
approve, handle a token, or delete a branch or a tag. Your approval of the last job makes the release
public.

A tag or a release that is out stays for good, also of an old preview. Each version gets its own.

## The change log

- Every change worth telling users about adds a line under `## Unreleased`, in the same pull request.
- Lines stand below the name of their area, such as `### Kernel`, `### Command line` or
  `### Documentation`. What breaks a project goes under `### Breaking changes`, and what is missing
  under `### Known limits`.
- Write each line without a line break, because GitHub would show the break on the release page.
- `prepare` turns `## Unreleased` into the section of the version, and puts the commands for installing
  on top. So `### Install` is not a heading for changes. If more comes in before the tag, `prepare` with
  the same version moves that there too. If its pull request is still open then, `prepare` says which
  lines are missing in it: close it and run `prepare` again, or merge `main` into its branch.
- A link names a file of the repository by its path, such as `docs/install.md`. Both commands check that
  the file exists. On the release page it becomes a full link.
- A version has no date until it is out. The date comes from GitHub, when `publish` runs again after the
  release. If that is forgotten, the next `prepare` does it. A version that was given up gets the line
  `Never released.`, and loses the commands for installing. Decide that before the next version: release
  the old one first if it should be in the list.

The documentation site shows the change log as a page. It changes only with
`cd apps/docs && bun run publish-site`.

## Each release

1. **Prepare.** `scripts/release.sh prepare`, with a version or without one: then it suggests some. Read
   the pull request, and merge it once it has its checks and [approvals](branches.md).
2. **npm token.** Each release gets a new one, because step 7 deletes it.
   [On npmjs.com](https://docs.npmjs.com/creating-and-viewing-access-tokens), your picture,
   *Access Tokens*, *Generate New Token*:

   | Field | Value |
   |---|---|
   | Bypass two-factor authentication | Not ticked. Staging does not need it |
   | Packages and scopes, permissions | *Read and write (stage only)* |
   | Select packages | *Only select packages and scopes*, then the scope `@auris-os` |
   | Organizations | *No access*. It is not needed for packages |
   | Expiration | 7 days |

   With this token, nobody can publish a package without your second factor. It can still move tags
   and deprecate versions. Store it on GitHub. This asks for it, does not show it, and replaces an
   older one:

   ```bash
   gh secret set NPM_TOKEN --env release --repo knoxpo/auris-micro-os
   ```

3. **Publish.** On `main`, `scripts/release.sh publish`. It pushes the tag, starts the workflow
   [Release](../.github/workflows/release.yml) on it, and prints the address of the run. The workflow
   builds and tests everything, and then waits for you. Pushing a tag alone starts nothing.
4. **Allow the last job.** Open the run, [*Review deployments*](https://docs.github.com/en/actions/how-tos/deploy/configure-and-manage-deployments/review-deployments),
   `release`, *Approve and deploy*. This is your yes: the release is public on GitHub at once, with all
   its files. So read its text before, in the job `assemble` or in the change log. The job also *stages*
   the packages on npm. From then on, their names are public there, with an empty version `0.0.0-stage`.
   The programs are not.
5. **Look at the release**, on the [releases page](https://github.com/knoxpo/auris-micro-os/releases).
   As long as there are only previews, the newest one is *Latest*, without the mark *Set as a
   pre-release*. After the first normal release, each preview has to keep that mark. The workflow sets
   it, and `publish` looks at it each time it runs.
6. **Approve on npm.** On npmjs.com, *Staged Packages* in your account: five packages, each with the tag
   `preview`, or `latest` for a normal release. `@auris-os/auris` comes last, because it needs the
   others. For the first preview, [look at the tags](#the-first-preview-on-npm) in between.
7. **Clean up.** Delete the token on npmjs.com, and the secret on GitHub:

   ```bash
   gh secret delete NPM_TOKEN --env release --repo knoxpo/auris-micro-os
   ```

8. **Write down the date.** `scripts/release.sh publish` again. It sees that the release is out, and opens
   a pull request with its date. Merge it in the same way, and publish the site.

npm needs this way. From January 2027, a token [can no longer publish directly](https://docs.npmjs.com/about-access-tokens),
and a package that does not exist yet [can be staged](https://docs.npmjs.com/staged-publishing).

## Rehearse

This builds and tests the newest `main`, and publishes nothing. Its job `assemble` lists what is in the
way of a release. Before the tag exists, only the tag may be missing.

```bash
gh workflow run release.yml --repo knoxpo/auris-micro-os --ref main
```

`publish` says whether the workflow has passed on the commit that it would tag.

## Once, before the first release

0.1.0-preview.1 and 0.1.0-preview.2 both came out on 1 January 2027. The first has the files that the
workflow built and tested on 28 December 2026, was released by hand, and is not on npm.

1. **npm account and organisation.** On npmjs.com, turn on two-factor authentication in your account.
   The packages belong to the organisation `auris-os`, which exists. Open it there, and check that your
   account is an owner of it.
2. **GitHub environment.** `release` exists, with a reviewer. In the repository's *Settings*,
   *Environments*, `release`: check that the reviewer is you, and that *Prevent self-review* is off,
   or you cannot approve a run that you started. Under *Deployment branches and tags*, choose *Selected
   branches and tags*, and add a rule with the type *Tag* and the pattern `v*`.

## The first preview on npm

Approve only `@auris-os/auris-linux-x64` first, and look at its tags:

```bash
curl -s https://registry.npmjs.org/-/package/@auris-os%2fauris-linux-x64/dist-tags
```

`preview` should name the preview, and `latest` the empty version `0.0.0-stage`. npm's documentation
does not say so, but it was so for another package that began with a preview. Then approve the other
three for the systems, and `@auris-os/auris` last. Look at its tags too:

```bash
curl -s https://registry.npmjs.org/-/package/@auris-os%2fauris/dist-tags
```

If `latest` names the preview there, an ordinary `npm install` would bring it. Move it back at once.
This needs npm on your computer and asks for your second factor. It has not been tried:

```bash
npm login
npm dist-tag add @auris-os/auris@0.0.0-stage latest
```

## If something goes wrong

- **A job failed.** `scripts/release.sh publish` offers to start the failed jobs again, with the same
  files. It does so also when the release is public already, because npm comes after it. After
  30 days it starts the whole workflow again. If the token has expired by then, store a new one first.
- **The last job ran twice.** It fills a draft that is there already, leaves a public release as it is,
  and skips packages that npm has or that wait there. If npm refuses one, it goes on with the others and
  names it at the end.
- **The tag is on GitHub, and the code is wrong.** Correct it on `main`, delete the draft if there is one,
  and prepare the next version. A version that was ever on npm cannot be used again.

`python3 -I scripts/release.py check` names everything that is in the way of a release, and without a
command the script explains itself. `scripts/check.sh` tests all this without a network.

## Later

Once the packages exist, npm can trust the workflow itself, [without a token](https://docs.npmjs.com/trusted-publishers).
If it is also allowed to use `npm publish`, and not only `npm stage publish`, the approval on GitHub
brings out the packages too, and steps 2, 6 and 7 are no longer needed.
Set that up for each of the five packages, with the workflow `release.yml` and the environment
`release`, not more than 2 days before the next release, because it expires otherwise. This has not
been tried.
