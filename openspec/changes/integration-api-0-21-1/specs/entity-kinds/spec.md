## REMOVED Requirements

### Requirement: Long simple command names are taken with a warning
**Reason**: Integration API 0.20.2 allows simple command names up to 60 characters, so a name of
21 to 60 characters is no longer longer than the API states.
**Migration**: None. Names up to 60 characters are taken without a warning; the check of the
names still refuses longer ones.
