// 原版点餐页面沿用自身请求。未收到明确结果时，重试复用同一个操作编号。
(() => {
  const prefix = '/api/onapp/tuyufood/ordering/';
  const ury = '/api/method/ury.ury.api.self_ordering.';
  const writes = new Set(['add_customer_items', 'request_bill'].map(name => prefix + name));
  const pending = new Map();
  const intents = new WeakMap();
  const browser = XMLHttpRequest.prototype;
  const {open, send} = browser;
  browser.open = function(method, target, ...rest) {
    const url = new URL(target, location.href);
    if (url.origin === location.origin && url.pathname.startsWith(ury)) {
      url.pathname = prefix + url.pathname.slice(ury.length);
      target = url.href;
    }
    intents.delete(this);
    if (String(method).toUpperCase() === 'POST' && url.origin === location.origin && writes.has(url.pathname)) {
      intents.set(this, url.pathname);
    }
    return open.call(this, method, target, ...rest);
  };
  browser.send = function(body) {
    const path = intents.get(this);
    if (path && typeof body === 'string') {
      const intent = path + '\n' + body;
      let operation = pending.get(intent);
      if (!operation) {
        operation = {id: crypto.randomUUID(), active: 0, settled: false};
        pending.set(intent, operation);
      }
      operation.active++;
      this.setRequestHeader('Idempotency-Key', operation.id);
      this.addEventListener('loadend', () => {
        if (this.status >= 200 && this.status < 500 && this.status !== 409) {
          operation.settled = true;
        }
        operation.active--;
        if (operation.settled && operation.active === 0 && pending.get(intent) === operation) {
          pending.delete(intent);
        }
      }, {once:true});
    }
    return send.call(this, body);
  };
})();
