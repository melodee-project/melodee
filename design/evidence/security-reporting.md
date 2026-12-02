# Private security-reporting route — verification (2026-12-02 UTC)

Command (read-only; no advisory created, no setting changed):

```sh
$ gh api repos/melodee-project/melodee/private-vulnerability-reporting
{"enabled":false}
$ python3 scripts/security-route.py check
FAIL: private vulnerability reporting is disabled for melodee-project/melodee
      enable GitHub Private Vulnerability Reporting: gh api -X PUT repos/melodee-project/melodee/private-vulnerability-reporting -F enabled=true
exit=1
```

Result: **not verified**. GitHub Private Vulnerability Reporting is the intended
route (`https://github.com/melodee-project/melodee/security/advisories/new`) but
it is disabled on the repository. Enabling it is a GitHub repository-setting
change, which this remediation branch is not permitted to make; the owner must
run the command above and then `python3 scripts/security-route.py check` to turn
this into a verified private channel.

`SECURITY.md` states the disabled state explicitly, does not publish a real
vulnerability, does not claim an SLA and does not claim production support.
