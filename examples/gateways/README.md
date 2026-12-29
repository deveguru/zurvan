# Payment gateways

Zurvan belongs to no payment company. `Gateway` in the library knows only the way they all share: ask for a payment, send the buyer to a page, ask whether the money came. Everything else is a description like the ones here, in alphabetical order. That a company is here, or is not, says nothing about it: there is no advertising and no partnership.

**These five were written from public documentation and other people's open code, and were tested only with made-up answers.** Compare them with the gateway's own documentation and make a test payment before real money.

```zur
fn buy(order: Order) -> Payment fails needs { Fs, Http, Env } {
    let gate = Gateway.read(Fs.read("gateway.json")?)?
    gate.start(order, ["merchant": Env.get("PAY_KEY") ?? ""])?
}
```

To add another gateway, write its description and send it here:

| | |
|---|---|
| `unit` | how many of the gateway's units one of yours is: 10 from toman to rial, 100 from dollar to cent, 1 when they are the same |
| `start`, `confirm` | `url`, `body` (JSON or a form), and when needed `headers` and `method` |
| `ok`, `good` | where the answer says how it went, and which values are good |
| `error` | where the reason stands |
| `id`, `reference` | where the payment number and the reference number stand |
| `page` | the address for the buyer, or `answer:PATH` when it comes in the answer |
| `amount` | where the confirmation says how much was paid; then it is compared |
| `{merchant}` and others | your keys, by the names you give them; `{amount} {order} {about} {back} {id}` are always there |
