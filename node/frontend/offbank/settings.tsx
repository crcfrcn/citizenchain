// 设置只维护本机清算行的 HTTPS 身份与节点端点。
import {useEffect,useState} from 'react';
import {sanitizeError} from '../client/tauri';
import {institutionReadApi} from '../institution/api';
import type {InstitutionDetail} from '../institution/types';
import {OffbankHttpsRows,OffbankUnregisterPage} from './node';
import {offbankApi,type ExitSnapshot,type HttpsStatus} from './api';
import {OffbankAddPage} from './register';
import {WindowNotice} from '../desktop/help';
import {t} from 'i18next';
import {useTranslation} from 'react-i18next';
import {rolesApi} from '../institution/roles';
import {roleSigners,type RoleSigner} from '../institution/assignments';
import {InstitutionBackButton} from '../institution';
import type {OffbankNodeOnChainInfo} from './types';

export function OffbankSettings({cid,onBack,onDeregistered}:{cid:string;onBack:()=>void;onDeregistered:()=>void}) {
  const [data,setData]=useState<{node:OffbankNodeOnChainInfo;detail:InstitutionDetail;https:HttpsStatus}|null>(null);
  const [error,setError]=useState('');

  useEffect(()=>{
    let active=true;
    setData(null);setError('');
    Promise.all([offbankApi.queryOffbankNodeInfo(cid),institutionReadApi.fetchInstitutionDetail(cid),offbankApi.httpsStatus(cid)])
      .then(([node,detail,https])=>{
        if(!active)return;
        if(!node||!detail)throw Error('未找到本机清算行登记');
        setData({node,detail,https});
      }).catch(e=>{if(active)setError(sanitizeError(e));});
    return ()=>{active=false;};
  },[cid]);

  return <>
    <InstitutionBackButton onBack={onBack}/>
    <h2>清算行设置</h2>
    {error&&<p role="alert">{error}</p>}
    {!data&&!error&&<p role="status">加载中…</p>}
    {data&&<SettingsTable detail={data.detail} node={data.node} https={data.https} onDeregistered={onDeregistered}/>}
  </>;
}

// 端点修改打开与添加共用的弹窗，注销仍使用自己的联署页面。
function SettingsTable({detail,node,https,onDeregistered}:{detail:InstitutionDetail;node:OffbankNodeOnChainInfo;https:HttpsStatus;onDeregistered:()=>void}){
  useTranslation();
  const cid=detail.cidNumber;
  const [local,setLocal]=useState(https);
  const update=local.update;
  const waiting=update?.state==='waiting'||update?.state==='applying';
  const endpoint=update&&local.domain?{...node,rpcDomain:local.domain,rpcPort:local.port}:node;
  const [editing,setEditing]=useState(false);
  const [httpsBusy,setHttpsBusy]=useState(false);
  const [managers,setManagers]=useState<RoleSigner[]>([]);
  const [exit,setExit]=useState<ExitSnapshot|null>(null);
  const [openingExit,setOpeningExit]=useState(false);
  const [error,setError]=useState('');
  useEffect(()=>{
    let active=true;
    rolesApi.getRoleAccess(cid,{cidNumber:cid}).then(records=>{
      if(active)setManagers(roleSigners(detail.roles,records)
        .filter(member=>member.roleCode==='LR'||member.roleCode==='SYSTEM_ADINISTRATOR'));
    }).catch(e=>{if(active)setError(sanitizeError(e));});
    return ()=>{active=false;};
  },[cid,detail]);
  useEffect(()=>{
    if(editing)return;
    let active=true;
    let timer:ReturnType<typeof setTimeout>|undefined;
    const refresh=async()=>{
      try {
        const status=await offbankApi.httpsStatus(cid);
        if(!active)return;
        setLocal(status);
        if(status.update?.state==='waiting'||status.update?.state==='applying'){
          timer=setTimeout(refresh,3000);
        }
      }catch(e){
        if(active){setError(sanitizeError(e));timer=setTimeout(refresh,3000);}
      }
    };
    void refresh();
    return ()=>{active=false;clearTimeout(timer);};
  },[cid,editing]);
  async function beginExit(){
    setOpeningExit(true);
    try {
      const snapshot = await offbankApi.exitSnapshot(cid);
      if(snapshot.count!=='0'||snapshot.liability!=='0')throw Error('仍有开户或用户负债，不能注销');
      setExit(snapshot);
    }catch(e){setError(sanitizeError(e));}
    finally{setOpeningExit(false);}
  }
  if(exit)return <OffbankUnregisterPage cidNumber={cid} fullName={detail.fullName} exit={exit}
    onBack={()=>setExit(null)} onSuccess={onDeregistered}/>;
  return <>
    {error&&<WindowNotice>{error}</WindowNotice>}
    {waiting&&<p role="status">{update?.state==='applying'?'待接管':'等待链上最终性'}</p>}
    {!editing&&update?.state==='failed'&&<WindowNotice>{update.reason||'端点修改失败'}</WindowNotice>}
    <table className="offbank-settings-table" aria-label="节点配置">
      <thead><tr><th scope="col">名称</th><th scope="col">值</th><th scope="col">操作</th></tr></thead>
      <tbody>
        <tr><th scope="row">公网域名和端口</th>
          <td>{waiting&&!local.domain?'未启用':<code>{endpoint.rpcDomain}:{endpoint.rpcPort}</code>}</td>
          <td><button type="button" disabled={httpsBusy||waiting||openingExit} onClick={()=>{setError('');setEditing(true);}}>修改</button></td>
        </tr>
        <OffbankHttpsRows key={endpoint.rpcDomain+':'+endpoint.rpcPort} cid={cid} domain={endpoint.rpcDomain}
          port={endpoint.rpcPort} peerId={node.peerId} registeredAt={node.registeredAt}
          busy={editing||waiting} onBusyChange={setHttpsBusy}/>
      </tbody>
    </table>
    {managers.length>0&&<button type="button" className="offbank-settings-exit" disabled={httpsBusy||editing||waiting||openingExit}
      onClick={()=>void beginExit()}>{t('reviewDeregisterOffbank')}</button>}
    {editing&&<OffbankAddPage current={endpoint} onClose={()=>setEditing(false)}
      onRegistered={()=>setEditing(false)}/>}
  </>;
}
