# Security

## Report a problem

Please do not open a public issue. Use **Report a vulnerability** on the
repository's Security tab, which only the maintainers can see. Describe what you
found and how to repeat it.

Only the newest release gets security fixes.

## What we protect against

NexMap opens files and text from other people, so it treats all of them as
hostile. These count as security problems:

- a file that crashes the app, runs code, or writes outside the place chosen
- anything that makes the app contact a network, other than GitHub for new versions
  once the person has agreed
- installing a new version that is not signed with our key, or an older one
- reading a password-protected project without its password
- private details left in a copy made to share

Password-protected projects use AES-256-GCM with a key made by PBKDF2-SHA-256 at
600,000 rounds. Some catalogue details stay readable on your computer: the file
name, tags, folder names, status, dates and the number of tasks. If a damaged
project list was ever replaced, the old one is kept and is not protected; NexMap
says so when you set a password, and offers to delete it.
