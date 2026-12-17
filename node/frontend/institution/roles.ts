// 岗位读取、激活及账户余额的唯一原生调用。 / The only native call for job reading, activation and account balance.
import {invoke} from '../client/tauri';
import type {RoleAccess,RoleAccessRequest,InstitutionRolesState,InstitutionRef} from './assignments';
export type ReserveSigner={role:string;person:string;account:string};
export type ReserveReview={requestHex:string;expiresAt:number;signers:ReserveSigner[]};
export type ReserveTransaction={requestId:string;requestJson:string;expectedPayloadHash:string;signNonce:number};
export type DesktopSystemChange =
 | {kind:'representative';person?:string;familyName:string;givenName:string}
 | {kind:'administrator';previous?:string;person?:string}
 | {kind:'accountAdministrators';people:string[]};
type DesktopSystemSigning =
 | {phase:'review';change:DesktopSystemChange}
 | {phase:'approval';requestHex:string}
 | {phase:'verify';requestHex:string;qrJson:string;responseJson:string}
 | {phase:'prepare';requestHex:string;proofs:string[]}
 | ({phase:'submit';requestHex:string;proofs:string[];responseJson:string} & Omit<ReserveTransaction,'requestJson'>);
export const rolesApi={
 systemAppointment:<T>(cid:string,signer:ReserveSigner,mode:0|1,input:DesktopSystemSigning)=>
  invoke<T>('system_appointment',{cid,role:signer.role,account:signer.account,mode,input}),
 reviewReserve:(cid:string,role:string,account:string,people:string[])=>invoke<ReserveReview>('review_reserve_appointment',{cid,role,account,people}),
 reserveApprovalQr:(cid:string,signer:ReserveSigner,requestHex:string)=>invoke<string>('build_reserve_appointment_approval',{cid,role:signer.role,account:signer.account,requestHex}),
 verifyReserveApproval:(cid:string,signer:ReserveSigner,requestHex:string,qrJson:string,responseJson:string)=>invoke<string>('verify_reserve_appointment_approval',{cid,role:signer.role,account:signer.account,requestHex,qrJson,responseJson}),
 prepareReserve:(cid:string,submitter:ReserveSigner,requestHex:string,proofs:string[])=>invoke<ReserveTransaction>('prepare_reserve_appointment',{cid,role:submitter.role,account:submitter.account,requestHex,proofs}),
 submitReserve:(cid:string,submitter:ReserveSigner,requestHex:string,proofs:string[],tx:ReserveTransaction,responseJson:string)=>invoke<{txHash:string}>('submit_reserve_appointment',{cid,role:submitter.role,account:submitter.account,requestHex,proofs,requestId:tx.requestId,expectedPayloadHash:tx.expectedPayloadHash,signNonce:tx.signNonce,responseJson}),
 getInstitutionRoles:(ref:InstitutionRef)=>invoke<InstitutionRolesState|null>('get_institution_roles',{cidNumber:ref.cidNumber,expectedInstitutionCode:ref.institutionCode??null}),
 buildRoleAccessRequest:(signerPublicKey:string,cidNumber:string,personCid:string,roleCode:string,ref?:InstitutionRef)=>invoke<RoleAccessRequest>('build_role_access_request',{signerPublicKey,cidNumber,personCid,roleCode,expectedInstitutionCode:ref?.institutionCode??null}),
 verifyRoleAccess:(requestId:string,signerPublicKey:string,expectedPayloadHash:string,payloadHex:string,responseJson:string)=>invoke<RoleAccess>('verify_role_access',{requestId,signerPublicKey,expectedPayloadHash,payloadHex,responseJson}),
 getRoleAccess:(cidNumber:string,ref?:InstitutionRef)=>invoke<RoleAccess[]>('get_role_access',{cidNumber,expectedInstitutionCode:ref?.institutionCode??null}),
 revokeRoleAccess:(cidNumber:string,personCid:string,roleCode:string,unlockPassword:string)=>invoke<void>('revoke_role_access',{cidNumber,personCid,roleCode,unlockPassword}),
 hasRoleAccess:()=>invoke<boolean>('has_role_access'),
 getAccountBalances:(accountIds:string[])=>invoke<Record<string,string|null>>('get_account_balances',{accountIds}),
};
