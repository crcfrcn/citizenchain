// 验证原版顾客页面的 AJAX 重投沿用首次操作编号。
import { test } from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {runInNewContext} from 'node:vm';

test('同一在途单复用编号，取得回执后下一张同内容订单使用新编号', () => {
  const code=readFileSync(new URL('../src/shop.js', import.meta.url), 'utf8');
  class Request extends EventTarget {
    headers=new Map();
    open(_method, url) { this.url = url; }
    send() {}
    setRequestHeader(name,value) {this.headers.set(name,value);}
    complete(status) {this.status=status;this.dispatchEvent(new Event('loadend'));}
  }
  let sequence=0;
  runInNewContext(code,{XMLHttpRequest:Request, URL, location:new URL('https://shop.example.invalid/order'),
    crypto:{randomUUID:()=>`test-request-${++sequence}`}});
  const send=()=>{
    const req=new Request();
    req.open('POST','/api/method/ury.ury.api.self_ordering.add_customer_items');
    req.send('{"session":"test-session","items":[]}');
    return req;
  };
  const first=send();
  assert.equal(new URL(first.url).pathname, '/api/onapp/tuyufood/ordering/add_customer_items');
  assert.equal(first.headers.get('Idempotency-Key'), 'test-request-1');
  const retry=send();
  assert.equal(first.headers.get('Idempotency-Key'), retry.headers.get('Idempotency-Key'));
  first.complete(200);
  const third=send();
  assert.equal(third.headers.get('Idempotency-Key'), first.headers.get('Idempotency-Key'));
  retry.complete(409);
  third.complete(200);
  const next=send();
  assert.notEqual(next.headers.get('Idempotency-Key'), first.headers.get('Idempotency-Key'));
});
