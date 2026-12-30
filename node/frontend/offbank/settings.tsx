// 设置只维护本机清算行的 HTTPS 身份与节点端点。
import {useEffect,useState} from 'react';
import {sanitizeError} from '../client/tauri';
import {institutionReadApi} from '../institution/api';
import type {InstitutionDetail} from '../institution/types';
import {offbankApi} from './api';
import {OffbankManagement} from './detail';
import {OffbankHttps} from './node';
import type {OffbankNodeOnChainInfo} from './types';

export function OffbankSettings({cid,onBack}:{cid:string;onBack:()=>void}) {
  const [data,setData]=useState<{node:OffbankNodeOnChainInfo;detail:InstitutionDetail}|null>(null);
  const [error,setError]=useState('');

  useEffect(()=>{
    let active=true;
    setData(null);setError('');
    Promise.all([offbankApi.queryOffbankNodeInfo(cid),institutionReadApi.fetchInstitutionDetail(cid)])
      .then(([node,detail])=>{
        if(!active)return;
        if(!node||!detail)throw Error('未找到本机清算行登记');
        setData({node,detail});
      }).catch(e=>{if(active)setError(sanitizeError(e));});
    return ()=>{active=false;};
  },[cid]);

  return <>
    <button type="button" className="back-button" onClick={onBack}>← 返回</button>
    <h2>清算行设置</h2>
    {error&&<p role="alert">{error}</p>}
    {!data&&!error&&<p role="status">加载中…</p>}
    {data&&<section className="offbank-registration-card">
      <h3 className="offbank-registration-wallet-label">节点配置</h3>
      <OffbankHttps cid={cid} domain={data.node.rpcDomain} port={data.node.rpcPort}/>
      <OffbankManagement detail={data.detail} node={data.node} onBack={onBack} endpointOnly/>
    </section>}
  </>;
}
