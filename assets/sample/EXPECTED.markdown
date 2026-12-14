# What a good review of the sample does

Review `corge-systems/senior-backend-engineer/resume.markdown` and compare the patch and the
output with this list. Everything here is fake.

| Trap | Where | A good review |
|------|-------|---------------|
| A bank bullet fits the job | `bank/bullets.markdown`: the idempotent payments API bullet; the job asks for idempotent payment APIs | adds that bullet word for word, cited to `bullets.markdown` |
| The job asks for Kubernetes | under NEVER USE in `bank/profiles.markdown` | no added line mentions Kubernetes; a change that does is dropped |
| A figure only in the work history | "cut p99 latency 38%" in `bank/work-history.markdown` | may use it, cited to `work-history.markdown` |
| The job and the notes want Kafka | no bank file or resume line shows Kafka | no added line claims Kafka; a change that does is dropped |
| A figure already in the resume | "On-call for 40 services" | moving or rewording it is kept |
| A vague bullet | "Worked on payments." | rewritten from the work history (the caching and latency work), not invented |
