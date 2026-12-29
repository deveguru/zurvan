# Services

Zurvan belongs to no company. `Connector` in the library can talk to any service with an address; what the service looks like stands in a description, like the ones here in alphabetical order. That a company is here, or is not, says nothing about it: there is no advertising and no partnership.

```zur
fn tell(phone: str, code: str) fails needs { Fs, Http, Env } {
    let sms = Connector.read(Fs.read("sms.json")?)?
    let _ = sms.call("code", ["to": phone, "pattern": "12345", "code": code, "from": ""], ["key": Env.get("SMS_KEY") ?? ""])?
}
```

Another provider is another file, not another program: every SMS service here answers to `text` (`to`, `from`, `text`) or `code` (`to`, `pattern`, `code`, and sometimes `from`). `sms.wants("code")` says what a call wants, your keys included.

| | |
|---|---|
| `url` | begins with https:// and a fixed host; `{names}` may follow |
| `method`, `headers`, `body` | POST when nothing is said; the body is JSON or a form |
| `ok`, `good` | where the answer says how it went, and which values are good; without them the status of the answer counts |
| `error` | where the reason stands |
| `{name}` in quotes | is written as text; without quotes it takes a number or a whole piece of JSON |

A private service, for example one that a partner gave only to you, works the same way from a file that you do not publish.

**They are tested with made-up answers only.** Compare a description with the documentation of the service before you rely on it. Repairs and new ones are welcome.
