// @vitest-environment jsdom
import {it,expect,vi} from 'vitest';
import React,{act} from 'react';
import {createRoot} from 'react-dom/client';
import {renderToStaticMarkup} from 'react-dom/server';
vi.mock('../../../node/frontend/on/login',()=>({LoginPage:()=>null,LoginView:()=>null}));
vi.mock('../../../node/frontend/on/qr',()=>({SigningExchange:({accept}:{accept:(v:string)=>void})=><button onClick={()=>accept("signature")}>签署</button>}));
import {fen,yuan,visible,Payments,OffbankApplication} from '../frontend/workspace';
it('金额精确到分，拒绝零、负数、指数和多余小数位',()=>{
  expect(fen('1000000.01')).toBe('100000001');
  expect(yuan('900719925474099301')).toBe('9007199254740993.01');
  expect(yuan('-1')).toBe('-0.01');
  for(const bad of ['0','-1','01','1.005','1e2',''])expect(()=>fen(bad)).toThrow();
});
it('管理岗只读，账户管理员单独开放出款',()=>{
  expect(visible(false)).toEqual(['overview','accounts','entries','settlements','audit']);
  expect(visible(true)).toEqual([...visible(false),'payment']);
});
it('非管理域名拒绝呈现登录及资金界面',()=>{
  expect(renderToStaticMarkup(<OffbankApplication/>)).toContain('工作台地址无效');
});

it('广播应答未知时只查询原哈希，翻页查单不会再次提交',async()=>{
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT',true);
  const quote={fee:'1',after:'200',capital:'100'};
  const replies=[quote,quote,{requestId:'id',requestJson:'qr',expectedPayloadHash:'payload',signNonce:1,signBlockNumber:0},
    {txHash:'original',cursor:12,accepted:false},{state:'pending',cursor:20},{state:'paid'}];
  const calls:{url:string;body:object}[]=[];
  vi.stubGlobal('fetch',async(url:string,init:RequestInit)=>{
    calls.push({url,body:JSON.parse(String(init.body))});
    return Response.json({code:0,data:replies.shift()});
  });
  const el=document.createElement('div'),root=createRoot(el),refresh=vi.fn();
  const click=async(label:string)=>act(async()=>{
    Array.from(el.querySelectorAll('button')).find(b=>b.textContent===label)!.click();
  });
  try{
    await act(async()=>root.render(<Payments refresh={refresh} overview={{cid:'bank',person:'person',canPay:true,
      funds:{balance:'301',capital:'201',available:'201',liability:'100',count:'1',cursor:null,
        rows:[{id:'1',recipient:'wallet',amount:'100',fee:'1',remark:'',signed:1,required:2,canSign:true}]}}}/>));
    await click('核对并联署');await click('确认并扫码签署');await click('签署');
    expect(el.textContent).toContain('提交应答未确认');
    expect(el.querySelector('form')).toBeNull();
    await click('查询最终结果');await click('查询最终结果');
    expect(calls.filter(c=>c.url.endsWith('/submit'))).toHaveLength(1);
    expect(calls.slice(-2)).toEqual([12,20].map(cursor=>({url:'/api/onapp/offbank/result',body:{txHash:'original',cursor}})));
    expect(refresh).toHaveBeenCalledOnce();
  }finally{await act(async()=>root.unmount());vi.unstubAllGlobals()}
});
