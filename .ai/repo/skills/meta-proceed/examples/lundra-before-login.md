# Lundra, cleaned, current and serving before login

Lundra is at 84 % disk. Its primary checkout is 113 commits behind and 430 packages are
waiting for an upgrade. Free the space, bring every checkout and package current, and make
sure the Majordomus hub starts at boot before anyone logs in. Take the `host:lundra` claim
first and leave the peer's running offload build alone. Prove the start with a reboot:
`/api/v1/ready` answers from the Mac and the boot journal shows no login before the hub.
Report each check as VERIFIED, PARTIAL or BLOCKED, and release the claim.
