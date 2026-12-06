// 法代始终对应唯一LR岗位，以人员CID任免，不编辑独立机构钱包。 / The legal representative always corresponds to the only LR position, appoints and dismisses according to personnel CID, and does not edit the wallet of independent institutions.
import { useEffect, useState, type CSSProperties } from 'react';
import { Button, Card, Descriptions, Input, Modal, Space } from 'antd';
import { IdentityCidInput } from '../controls/IdentityCidInput';
import { IdentityCidText } from '../codes/identityCid';
import { GovernanceReview, GovernanceStatus, useGovernanceState, type GovernanceDraft, type GovernanceViewProps } from './GovernanceReview';
import { governanceProposers, representativeChanges } from './governance';
import { notice } from '../controls/notice';
import { CID_MODAL_Z_INDEX } from '../controls/modalStack';
import type { Institution, InstitutionDetail } from './api';
import { LegalRepresentativePhoto } from './Photo';
import { adminRequest } from '../workspace/http';

type RepresentativeProps = GovernanceViewProps & { institution?: Institution };

const detailCell: CSSProperties = {
  height: 40, boxSizing: 'border-box', padding: '8px 16px', fontSize: 14,
  lineHeight: '20px', verticalAlign: 'middle',
};

function RepresentativeValue({ value, cid = false }: { value: string; cid?: boolean }) {
  return <span title={value} style={{ display: 'block', height: 20, lineHeight: '20px', whiteSpace: 'nowrap', overflow: 'hidden', textOverflow: 'ellipsis' }}>
    {cid ? <IdentityCidText value={value} /> : value}
  </span>;
}

export function RepresentativeView(props: RepresentativeProps) { return <RepresentativePanel key={`${props.auth.accessToken}|${props.auth.personCid}|${props.auth.bindingRevision}|${props.auth.accountId}|${props.auth.institutionCidNumber}|${props.auth.roleCode}|${props.cidNumber}`} {...props}/>; }
function RepresentativePanel(props: RepresentativeProps) {
  const { state, error, loading, reload } = useGovernanceState(props);
  const [open, setOpen] = useState(false), [personCid, setPersonCid] = useState(''), [familyName, setFamilyName] = useState(''), [givenName, setGivenName] = useState('');
  const [draft, setDraft] = useState<GovernanceDraft | null>(null);
  const [photoInstitution, setPhotoInstitution] = useState<Institution | null>(null);
  const [photoError, setPhotoError] = useState(false);
  const [photoRevision, setPhotoRevision] = useState(0);
  const representativeCid = state?.representative?.personCid;
  useEffect(() => {
    setPhotoInstitution(null);
    setPhotoError(false);
    if (!representativeCid || props.institution) return;
    const controller = new AbortController();
    // 机构详情调用方复用已加载资料；独立工作台沿用原同源机构详情读取接口。
    adminRequest<InstitutionDetail>(`/api/institutions/${encodeURIComponent(props.cidNumber)}`, props.auth, { signal: controller.signal })
      .then(detail => { if (!controller.signal.aborted && detail.institution.cidNumber === props.cidNumber) setPhotoInstitution(detail.institution); })
      .catch(() => { if (!controller.signal.aborted) setPhotoError(true); });
    return () => controller.abort();
  }, [representativeCid, state?.blockHash, props.institution, props.cidNumber, props.auth.accessToken, photoRevision]);
  if (!state) return <GovernanceStatus loading={loading} error={error} reload={reload}/>;
  const role = state.roles.find(r => r.roleCode === state.legalRoleCode && r.active);
  const writable = props.canWrite !== false && role?.seats === 1 && governanceProposers(props.auth, state).length > 0;
  const current = state.representative;
  const institution = props.institution ?? photoInstitution;
  const photo = current && institution?.cidNumber === props.cidNumber && institution.legalRepresentative?.cid_number === current.personCid
    ? institution : null;
  const propose = () => {
    try {
      // 更换只接受明确的目标人员，空输入不得走原解除载荷。
      const person = personCid.trim();
      if (!person) throw new Error('请输入新法定代表人身份CID号');
      const changes = representativeChanges(state, person, familyName, givenName);
      setDraft({ title: '确认更换法定代表人', changes, rows: [
        { label: '法定代表人', before: current ? `${current.familyName}${current.givenName} · ${current.personCid}` : '空缺', after: `${familyName.trim()}${givenName.trim()} · ${person}` },
        { label: '唯一LR任职', before: role?.assignments.map(a => a.personCid).join('；') || '空缺', after: person },
      ] }); setOpen(false);
    } catch (failure) { notice.error(failure, '法定代表人变更校验失败'); }
  };
  return <Card title="法定代表人"
    extra={<Space><Button onClick={reload}>刷新</Button><Button type="primary" disabled={!writable} onClick={() => { setPersonCid(''); setFamilyName(''); setGivenName(''); setOpen(true); }}>{current ? '更换' : '设置'}</Button></Space>}>
    <style>{`.representative-details.ant-descriptions-bordered > .ant-descriptions-view > table { table-layout: fixed; } .representative-details .ant-descriptions-row { height: 40px; }`}</style>
    <div style={{ display: 'flex', flexWrap: 'wrap', gap: 24, alignItems: 'flex-start' }}>
      <div style={{ flexShrink: 0 }}>
        <LegalRepresentativePhoto auth={props.auth} path={photo?.photoPath} name={photo?.photoName}/>
        {photoError && <div style={{ maxWidth: 120, marginTop: 8, fontSize: 12 }}>照片资料读取失败<Button type="link" size="small" onClick={() => setPhotoRevision(value => value + 1)}>重试</Button></div>}
      </div>
      <Descriptions className="representative-details" column={1} size="small" bordered
        style={{ flex: '1 1 320px', minWidth: 0 }} styles={{ label: { ...detailCell, width: 120, minWidth: 120, maxWidth: 120 }, content: { ...detailCell, overflow: 'hidden' } }}>
        <Descriptions.Item label="姓名"><RepresentativeValue value={current ? `${current.familyName}${current.givenName}` : '暂无法定代表人'}/></Descriptions.Item>
        <Descriptions.Item label="身份CID号"><RepresentativeValue value={current?.personCid || '-'} cid/></Descriptions.Item>
      </Descriptions>
    </div>
    <Modal title="选择新的法定代表人" cancelText="取消" open={open} onCancel={() => setOpen(false)} onOk={propose} okText="核对变更" zIndex={CID_MODAL_Z_INDEX.business}>
      <IdentityCidInput aria-label="新法定代表人身份CID号" placeholder="完整人员CID" value={personCid} onChange={e => setPersonCid(e.target.value)}/>
      <Input aria-label="法定代表人姓" placeholder="姓" value={familyName} onChange={e => setFamilyName(e.target.value)} style={{ marginTop: 12 }}/>
      <Input aria-label="法定代表人名" placeholder="名" value={givenName} onChange={e => setGivenName(e.target.value)} style={{ marginTop: 12 }}/>
    </Modal>
    <GovernanceReview auth={props.auth} state={state} draft={draft} onClose={() => setDraft(null)} onSubmitted={reload}/>
  </Card>;
}
