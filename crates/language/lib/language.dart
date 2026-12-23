// 公民产品共用语言资源与格式化；产品UI、偏好存储及生命周期由调用方持有。
import 'package:flutter/material.dart';
import 'package:flutter_localizations/flutter_localizations.dart';

import 'strings.dart';
import 'cupertino.dart';
import 'catalog.dart';
export 'strings.dart';

abstract final class Language {
  static const delegates = <LocalizationsDelegate<dynamic>>[
    AppStrings.delegate,
    PashtoCupertinoDelegate(),
    GlobalMaterialLocalizations.delegate,
    GlobalCupertinoLocalizations.delegate,
    GlobalWidgetsLocalizations.delegate,
  ];
  static const supportedLocales = AppStrings.supportedLocales;
  static final menuLocales = List<Locale>.unmodifiable(menuTags.map(parseTag));
  static AppStrings of(BuildContext context) => AppStrings.of(context);
  static AppStrings forLocale(Locale locale) => lookupAppStrings(locale);
  static String get(
    String tag,
    String key, [
    Map<String, Object?> values = const {},
  ]) => message(parseTag(tag), key, values);
  static String message(
    Locale locale,
    String key, [
    Map<String, Object?> values = const {},
  ]) => localizedMessage(forLocale(locale), key, values);
  static String reviewText(
    AppStrings strings,
    String message,
    List<String> values,
  ) {
    return switch (message) {
      "公民付按次付款" => strings.reviewCitizenPayOnce,
      "付款方" => strings.reviewCitizenPayPayer,
      "收款方" => strings.reviewCitizenPayRecipient,
      "删除 {arg0} 位联系人" => strings.reviewRemoveContacts(values[0]),
      "支付 {arg0} {arg1}，充值到指定公民账户" => strings.reviewPayToTopUp(
        values[0],
        values[1],
      ),
      "登记 {arg0} 的本机MLS公钥" => strings.reviewRegisterThisDeviceS(values[0]),
      "{arg0}（账户 {arg1}）" => strings.reviewAccount(values[0], values[1]),
      "链上中国操作确认" => strings.reviewConfirmOnstateOperation,
      "跨链转出资产" => strings.reviewSendAssetsToAnother,
      "在本链转出外来资产" => strings.reviewTransferAForeignAsset,
      "固定支付数量换币，低于最少到账则失败" => strings.reviewSwapAFixedInput,
      "固定到账数量换币，高于最大支付则失败" => strings.reviewSwapForAFixed,
      "{arg0}笔转账，本金{arg1}{arg2}" => strings.reviewTransfersTotalingBeforeFees(
        values[0],
        values[1],
        values[2],
      ),
      "转账 {arg0} {arg1} 给 {arg2}{arg3}" => strings.reviewTransferTo(
        values[0],
        values[1],
        values[2],
        values[3],
      ),
      "{arg0}提案转账 {arg1} {arg2} 给 {arg3}" =>
        strings.reviewProposesTransferringTo(
          values[0],
          values[1],
          values[2],
          values[3],
        ),
      "内部投票 提案 #{arg0}：{arg1}" => strings.reviewInternalVoteOnProposal(
        values[0],
        values[1],
      ),
      "触发提案 #{arg0} 终态执行" => strings.reviewTriggerFinalExecutionOf(values[0]),
      "取消已通过但不可执行的提案 #{arg0}" => strings.reviewCancelApprovedProposalThat(
        values[0],
      ),
      "联合投票 {arg0} 对提案 #{arg1}：{arg2}" => strings.reviewJointVoteByOn(
        values[0],
        values[1],
        values[2],
      ),
      "公民投票 提案 #{arg0}：{arg1}" => strings.reviewCitizenVoteOnProposal(
        values[0],
        values[1],
      ),
      "公民普选 提案 #{arg0}：投给 {arg1}" => strings.reviewCitizenElectionForProposal(
        values[0],
        values[1],
      ),
      "机构岗位互选 提案 #{arg0}：{arg1} 席位投给 {arg2}" =>
        strings.reviewInstitutionalRoleElectionFor(
          values[0],
          values[1],
          values[2],
        ),
      "授权{arg0}本机岗位访问" => strings.reviewAuthorizeLocalAccessTo(values[0]),
      "更新{arg0}「{arg1}」({arg2})" => strings.reviewUpdate(
        values[0],
        values[1],
        values[2],
      ),
      "为{arg0} {arg1} 新增 {arg2} 个机构账户" =>
        strings.reviewAddInstitutionAccountsFor(
          values[0],
          values[1],
          values[2],
        ),
      "{arg0} {arg1} 发起岗位/任职治理" => strings.reviewProposeGovernanceOfRoles(
        values[0],
        values[1],
      ),
      "{arg0} {arg1} 发起原生政策" => strings.reviewProposeAnInstitutionPolicy(
        values[0],
        values[1],
      ),
      "注册局配置{arg0} {arg1} 的岗位任职" =>
        strings.reviewRegistryConfigureRoleAppointments(values[0], values[1]),
      "决议发行 {arg0} {arg1}（{arg2} 项分配）" =>
        strings.reviewIssueByResolutionAllocations(
          values[0],
          values[1],
          values[2],
        ),
      "发行资产 {arg0}（{arg1}），初始供应 {arg2}" => strings.reviewIssueAssetWithInitial(
        values[0],
        values[1],
        values[2],
      ),
      "资产 #{arg0} 增发 {arg1} raw 到 {arg2}" => strings.reviewMintBaseUnitsOf(
        values[0],
        values[1],
        values[2],
      ),
      "资产 #{arg0} 从 {arg1} 销毁 {arg2} raw" => strings.reviewBurnBaseUnitsOf(
        values[0],
        values[1],
        values[2],
      ),
      "关闭资产 #{arg0}" => strings.reviewCloseAsset(values[0]),
      "资产 #{arg0} 划转 {arg1} raw：{arg2} → {arg3}" =>
        strings.reviewTransferBaseUnitsOf(
          values[0],
          values[1],
          values[2],
          values[3],
        ),
      "{arg0}资产 #{arg1} 持仓 {arg2}" => strings.reviewHoldingsOfAsset(
        values[0],
        values[1],
        values[2],
      ),
      "监管扣押资产 #{arg0} {arg1} raw（{arg2}）" =>
        strings.reviewConfiscateBaseUnitsOf(values[0], values[1], values[2]),
      "监管划转资产 #{arg0} {arg1} raw：{arg2} → {arg3}" =>
        strings.reviewForceTransferBaseUnits(
          values[0],
          values[1],
          values[2],
          values[3],
        ),
      "监管封禁资产 #{arg0}" => strings.reviewRegulatoryClosureOfAsset(values[0]),
      "创建个人多签「{arg0}」（{arg1} 管理员，普通阈值 {arg2}，注册全员同意，入金 {arg3} {arg4}）" =>
        strings.reviewCreatePersonalMultisigAdmins(
          values[0],
          values[1],
          values[2],
          values[3],
          values[4],
        ),
      "提案关闭{arg0}账户 {arg1}(余额转 {arg2})" =>
        strings.reviewProposeClosingTheAccount(values[0], values[1], values[2]),
      "提案关闭{arg0} {arg1}" => strings.reviewProposeClosing(values[0], values[1]),
      "安全基金转账 {arg0} {arg1} 给 {arg2}" => strings.reviewTransferFromTheSafety(
        values[0],
        values[1],
        values[2],
      ),
      "机构 {arg0} 决议销毁 {arg1} {arg2}" =>
        strings.reviewInstitutionBurnByResolution(
          values[0],
          values[1],
          values[2],
        ),
      "{arg0} 管理员集合变更：{arg1} → {arg2} 人，阈值 {arg3}" =>
        strings.reviewChangeAdministratorsFromTo(
          values[0],
          values[1],
          values[2],
          values[3],
        ),
      "机构 {arg0} GRANDPA 密钥紧急恢复（本机构内部投票）" =>
        strings.reviewEmergencyRecoveryOfInstitution(values[0]),
      "机构 {arg0} GRANDPA 密钥正常更换" =>
        strings.reviewScheduledRotationOfInstitution(values[0]),
      "发起立法「{arg0}」（{arg1}·{arg2}，{arg3} 章 {arg4} 条，时间戳 {arg5} 生效）" =>
        strings.reviewProposeEnactingChaptersArticles(
          values[0],
          values[1],
          values[2],
          values[3],
          values[4],
          values[5],
        ),
      "发起修法「{arg0}」（法律 #{arg1}·{arg2}，{arg3} 章 {arg4} 条，时间戳 {arg5} 生效）" =>
        strings.reviewProposeAmendingLawChapters(
          values[0],
          values[1],
          values[2],
          values[3],
          values[4],
          values[5],
        ),
      "发起废法 法律 #{arg0}（{arg1}）" => strings.reviewProposeRepealingLaw(
        values[0],
        values[1],
      ),
      "代表机构表决 立法提案 #{arg0}：{arg1}" =>
        strings.reviewRepresentativeInstitutionVoteOn(values[0], values[1]),
      "特别案公投 立法提案 #{arg0}：{arg1}" =>
        strings.reviewSpecialReferendumOnLegislative(values[0], values[1]),
      "确认公民参选身份上链：{arg0}" => strings.reviewConfirmOnChainCandidate(values[0]),
      "确认公民身份上链：{arg0}" => strings.reviewConfirmOnChainCitizen(values[0]),
      "吊销公民链上身份：{arg0}" => strings.reviewRevokeOnChainCitizen(values[0]),
      "自助注册匿名身份：{arg0}" => strings.reviewRegisterAnonymousIdentityDirectly(
        values[0],
      ),
      "授权公民号自助换绑：{arg0}" => strings.reviewAuthorizeSelfServiceAccount(
        values[0],
      ),
      "提交公民号自助换绑：{arg0}" => strings.reviewSubmitSelfServiceAccount(values[0]),
      "注册局吊销 CID 号:{arg0}" => strings.reviewRegistryRevokeCid(values[0]),
      "声明清算行节点 {arg0} @ {arg1}:{arg2}" => strings.reviewDeclareOffbankNode(
        values[0],
        values[1],
        values[2],
      ),
      "更新清算行 {arg0} 端点 → {arg1}:{arg2}" => strings.reviewUpdateOffbankS(
        values[0],
        values[1],
        values[2],
      ),
      "注销清算行节点 {arg0}" => strings.reviewDeregisterOffbankNode(values[0]),
      "清算行 {arg0} 提案调整链下费率为 {arg1} BP" =>
        strings.reviewOffbankProposeSetting(values[0], values[1]),
      "设置地址库版本 {arg0}" => strings.reviewSetAddressCatalogVersion(values[0]),
      "发布{arg0} {arg1}" => strings.reviewPublish(values[0], values[1]),
      "授权发布 {arg0} {arg1} 到 {arg2}" => strings.reviewAuthorizeReleaseOfTo(
        values[0],
        values[1],
        values[2],
      ),
      "授权部署 {arg0} {arg1} 到 {arg2}" => strings.reviewAuthorizeDeploymentOfTo(
        values[0],
        values[1],
        values[2],
      ),
      "签名请求指定的账户与所选账户不一致，已拒绝签名" => strings.reviewSigningRefusedTheRequest,
      "未登记的签名动作，已拒绝签名" => strings.reviewSigningRefusedThisAction,
      "登录二维码载荷无效" => strings.reviewTheSignInQr,
      "登录链上中国平台" => strings.reviewSignInToOnstate,
      "Runtime 升级签名载荷必须是 32 字节哈希，已拒绝签名" => strings.reviewSigningRefusedARuntime,
      "占号/换绑签名载荷无法解码，已拒绝签名" => strings.reviewSigningRefusedTheCid,
      "签名载荷创世哈希格式无效，已拒绝签名" => strings.reviewSigningRefusedThePayload,
      "二维码过期时间与授权载荷不一致，已拒绝签名" => strings.reviewSigningRefusedTheQr,
      "注册局首次绑定,把 CID {arg0} 绑定到你的账户" => strings.reviewRegistryFirstTimeBinding(
        values[0],
      ),
      "注册局换绑,把 CID {arg0} 绑定到你的新账户" => strings.reviewRegistryRebindingLinkCid(
        values[0],
      ),
      "签名字段缺少中文名称，已拒绝签名" => strings.reviewSigningRefusedAReview,
      "充值目标账户与签名账户不一致，已拒绝签名" => strings.reviewSigningRefusedTheTop,
      "收款账户不能与付款账户相同，已拒绝签名" => strings.reviewSigningRefusedTheRecipient,
      "普通链交易不能只签 32 字节哈希，已拒绝签名" => strings.reviewSigningRefusedAnOrdinary,
      "签名载荷无法解码，已拒绝签名" => strings.reviewSigningRefusedThePayload85,
      "兑换收款账户必须是当前签名账户" => strings.reviewTheCurrentSigningAccount,
      "二维码已过期，已拒绝签名" => strings.reviewSigningRefusedTheQr87,
      "换绑授权的当前账户与签名账户不一致，已拒绝签名" => strings.reviewSigningRefusedTheCurrent,
      "链上交易必须携带完整 SigningPayload，已拒绝裸 call data" =>
        strings.reviewSigningRefusedAnOn,
      "交易创世哈希格式无效，已拒绝签名" => strings.reviewSigningRefusedTheTransaction,
      "交易格式版本不受当前钱包支持，请升级公民钱包" => strings.reviewThisWalletDoesNot,
      "授权账户或期限与签名请求不符，已拒绝签名" => strings.reviewSigningRefusedTheAuthorized,
      "联系人删除账户与签名请求不一致，已拒绝签名" => strings.reviewSigningRefusedTheContact,
      "MLS登记账户或签发时间与签名请求不一致，已拒绝签名" => strings.reviewSigningRefusedTheMls,
      "广场动作账户或过期时间与签名请求不一致，已拒绝签名" => strings.reviewSigningRefusedTheFeed,
      "生产批准过期时间与签名请求不一致，已拒绝签名" => strings.reviewSigningRefusedTheProduction,
      "签名动作缺少中文名称，已拒绝签名" => strings.reviewSigningRefusedTheAction,
      "签名动作未登记，已拒绝签名" => strings.reviewSigningRefusedTheAction99,
      "签名动作和载荷内容不匹配，已拒绝签名" => strings.reviewSigningRefusedTheAction100,
      "登录确认" => strings.reviewConfirmSignIn,
      "公民签名确认" => strings.reviewConfirmCitizenSignature,
      "本机岗位授权" => strings.reviewAuthorizeLocalRoleAccess,
      "Runtime 升级签名" => strings.reviewSignRuntimeUpgrade,
      "广场账户动作签名" => strings.reviewSignPublicFeedAccount,
      "注册局占号绑定确认" => strings.reviewConfirmCidReservationAnd,
      "注册局换绑账户确认" => strings.reviewConfirmAccountRebindingBy,
      "MLS设备登记" => strings.reviewRegisterMlsDevice,
      "生产发布授权" => strings.reviewAuthorizeProductionRelease,
      "节点部署批准" => strings.reviewApproveNodeDeployment,
      "公民服务端 Cloudflare 发布授权" =>
        strings.reviewAuthorizeCitizenserveCloudflareRelease,
      "充值信息确认" => strings.reviewConfirmTopUpDetails,
      "公民号自助换绑授权" => strings.reviewAuthorizeSelfServiceCid,
      "删除联系人" => strings.uiDeleteContact,
      "转账" => strings.transferMoney,
      "发起创建个人多签" => strings.reviewProposeCreatingAPersonal,
      "发起关闭个人多签" => strings.reviewProposeClosingAPersonal,
      "发起个人多签管理员变更" => strings.reviewProposeChangingPersonalMultisig,
      "发起决议发行" => strings.reviewProposeIssuanceByResolution,
      "终结提案" => strings.reviewFinalizeProposal,
      "重试已通过提案" => strings.reviewRetryApprovedProposal,
      "取消已通过提案" => strings.reviewCancelApprovedProposal,
      "登记投票身份" => strings.reviewRegisterVotingIdentity,
      "注册公民参选身份" => strings.reviewRegisterAsACandidate,
      "更新公民链上身份" => strings.reviewUpdateOnChainCitizen,
      "更新公民参选身份" => strings.reviewUpdateCandidateIdentity,
      "吊销公民链上身份" => strings.reviewRevokeOnChainCitizen129,
      "自助注册CID" => strings.reviewRegisterCidDirectly,
      "注册局占用CID" => strings.reviewReserveCidAsRegistrar,
      "注册局换绑CID钱包账户" => strings.reviewRebindACidWallet,
      "注册局吊销CID" => strings.reviewRevokeCidAsRegistrar,
      "公民号自助换绑交易" => strings.reviewSubmitSelfServiceCid,
      "发起 Runtime 升级" => strings.reviewProposeRuntimeUpgrade,
      "开发者直升 Runtime" => strings.reviewDirectDeveloperRuntimeUpgrade,
      "发起决议销毁" => strings.reviewProposeBurningByResolution,
      "发起 GRANDPA 密钥紧急恢复" => strings.reviewProposeEmergencyGrandpaKey,
      "正常更换 GRANDPA 密钥" => strings.reviewScheduleRegularGrandpaKey,
      "发起机构转账" => strings.reviewProposeInstitutionTransfer,
      "发起安全基金转账" => strings.reviewProposeSafetyFundTransfer,
      "绑定清算行" => strings.reviewLinkOffbank,
      "充值到清算行" => strings.reviewDepositToOffbank,
      "从清算行提现" => strings.reviewWithdrawFromOffbank,
      "切换清算行" => strings.reviewSwitchOffbank,
      "提案调整链下费率" => strings.reviewProposeNewOffbank,
      "登记清算行" => strings.reviewRegisterOffbank,
      "更新清算行端点" => strings.reviewUpdateOffbankEndpoint,
      "注销清算行" => strings.reviewDeregisterOffbank,
      "内部投票" => strings.reviewInternalVote,
      "联合岗位投票" => strings.reviewJointRoleVote,
      "联合公民投票" => strings.reviewJointCitizenVote,
      "公民普选投票" => strings.reviewCitizenElectionVote,
      "机构岗位互选投票" => strings.reviewInstitutionalRoleElectionVote,
      "发起立法" => strings.uiInitiateLegislation,
      "发起修法" => strings.reviewProposeAmendingALaw,
      "发起废法" => strings.reviewProposeRepealingALaw,
      "代表机构表决" => strings.reviewRepresentativeInstitutionVote,
      "特别案公投" => strings.reviewSpecialReferendum,
      "行政签署" => strings.reviewExecutiveSignature,
      "三人会签" => strings.reviewThreePartyCountersignature,
      "护宪终审" => strings.reviewFinalConstitutionalReview,
      "遇错停止" => strings.reviewStopBatchOnFirst,
      "整批成功" => strings.reviewExecuteBatchAtomically,
      "逐笔成功" => strings.reviewContinueAfterIndividualErrors,
      "跨链转账" => strings.reviewCrossChainTransfer,
      "外来资产本链转账" => strings.reviewLocalTransferOfForeign,
      "固定支付数量兑换" => strings.reviewSwapExactInputAmount,
      "固定到账数量兑换" => strings.reviewSwapExactOutputAmount,
      "发起关闭公权机构" => strings.reviewProposeClosingPublicInstitution,
      "更新公权机构信息" => strings.reviewUpdatePublicInstitutionDetails,
      "新增公权机构账户" => strings.reviewAddPublicInstitutionAccounts,
      "发起公权机构治理" => strings.reviewProposePublicInstitutionGovernance,
      "登记公权机构岗位与任职" => strings.reviewRegisterPublicInstitutionRoles,
      "发起公权机构原生政策" => strings.reviewProposePublicInstitutionPolicy,
      "发起关闭私权机构" => strings.reviewProposeClosingPrivateInstitution,
      "更新私权机构信息" => strings.reviewUpdatePrivateInstitutionDetails,
      "新增私权机构账户" => strings.reviewAddPrivateInstitutionAccounts,
      "发起私权机构治理" => strings.reviewProposePrivateInstitutionGovernance,
      "登记私权机构岗位与任职" => strings.reviewRegisterPrivateInstitutionRoles,
      "发起私权机构原生政策" => strings.reviewProposePrivateInstitutionPolicy,
      "设置地址目录版本" => strings.reviewSetAddressCatalogVersion193,
      "设置地址名称" => strings.reviewSetAddressName,
      "删除地址名称" => strings.reviewRemoveAddressName,
      "设置详细地址" => strings.reviewSetDetailedAddress,
      "删除详细地址" => strings.reviewRemoveDetailedAddress,
      "发布广场动态" => strings.reviewPublishPublicFeedPost,
      "机构账户数量" => strings.reviewInstitutionAccountCount,
      "账户" => strings.reviewAccount206,
      "账户名称" => strings.reviewAccountName,
      "机构账户名称" => strings.reviewInstitutionAccountNames,
      "账户存续" => strings.reviewAccountPreservation,
      "操作类型" => strings.reviewOperationType,
      "操作机构身份CID号" => strings.reviewActingInstitutionCid,
      "操作省份" => strings.reviewActingProvince,
      "操作岗位" => strings.reviewActingRoleCode,
      "地址详情" => strings.reviewDetailedAddress,
      "本地地址编号" => strings.reviewLocalAddressNumber,
      "地址名称" => strings.reviewAddressName,
      "地址名称代码" => strings.reviewAddressNameCode,
      "管理员" => strings.uiAdministrator,
      "管理员人数" => strings.reviewAdministratorCount,
      "变更后哈希" => strings.reviewNewHash,
      "分配项数" => strings.reviewAllocationCount,
      "固定支付数量" => strings.reviewExactInputAmount,
      "最大支付数量" => strings.reviewMaximumInputAmount,
      "固定到账数量" => strings.reviewExactOutputAmount,
      "最少到账数量" => strings.reviewMinimumOutputAmount,
      "金额" => strings.amount,
      "投票意见" => strings.reviewVoteChoice,
      "条数" => strings.reviewItemCount,
      "产物 SHA-256" => strings.reviewArtifactSha,
      "付款资产合约" => strings.reviewPaymentAssetContract,
      "资产说明" => strings.reviewAssetDescription,
      "资产发行链创世哈希" => strings.reviewAssetOriginChainGenesis,
      "清算行身份CID号" => strings.reviewOffbankCid,
      "批次编号" => strings.reviewDeletionBatch,
      "变更前哈希" => strings.reviewPreviousHash,
      "收款账户" => strings.reviewRecipientAccount,
      "出生日期" => strings.reviewDateOfBirth,
      "出生地" => strings.reviewPlaceOfBirth,
      "地址库哈希" => strings.reviewAddressCatalogHash,
      "地址库版本" => strings.reviewAddressCatalogVersion,
      "公民链创世哈希" => strings.reviewCitizenchainGenesisHash,
      "挑战编号" => strings.reviewChallengeId,
      "章数" => strings.reviewChapterCount,
      "身份CID号" => strings.reviewCid,
      "公民性别" => strings.reviewSexOnCitizenRecord,
      "身份状态" => strings.reviewIdentityStatus,
      "市级代码" => strings.reviewCityCode,
      "充值到账金额" => strings.reviewEstimatedCitizencoinAmount,
      "付款配置指纹" => strings.reviewPaymentConfigurationFingerprint,
      "最终部署配置 SHA-256" => strings.reviewFinalDeploymentConfigurationSha,
      "删除联系人及版本" => strings.reviewContactsAndRevisionsTo,
      "内容哈希" => strings.reviewContentHash,
      "创建阈值" => strings.reviewCreationThreshold,
      "当前绑定账户" => strings.reviewCurrentLinkedAccount,
      "节点类别" => strings.reviewNodeCategory,
      "目标国家链" => strings.reviewDestinationNationalChain,
      "生效时间戳" => strings.reviewEffectiveTimestamp,
      "合格选民数" => strings.reviewEligibleVoterCount,
      "执行国家链" => strings.reviewExecutingNationalChain,
      "执行费付款说明" => strings.reviewExecutionFeePayerDetails,
      "行政机构身份CID号" => strings.reviewExecutiveInstitutionCid,
      "登记前机构状态指纹" => strings.reviewPreRegistrationInstitutionFingerprint,
      "到期时间" => strings.reviewExpirationTime,
      "姓" => strings.uiLastName,
      "费用承担方" => strings.reviewFeePayerDetails,
      "手续费处理" => strings.reviewFeePolicy,
      "预计手续费" => strings.reviewEstimatedFee,
      "机构本国语言全称" => strings.reviewFullInstitutionNameIn,
      "机构英文全称" => strings.reviewFullInstitutionNameIn281,
      "机构中文全称" => strings.reviewFullInstitutionNameIn282,
      "创世哈希" => strings.reviewGenesisHash,
      "名" => strings.uiName,
      "治理动作" => strings.reviewGovernanceAction,
      "治理详情" => strings.reviewGovernanceDetails,
      "表决院" => strings.reviewVotingChamber,
      "身份类型" => strings.reviewIdentityType,
      "支付资产" => strings.reviewPaymentAsset,
      "机构账户" => strings.reviewInstitutionAccount,
      "机构码" => strings.reviewInstitutionCode,
      "签发时间" => strings.reviewIssuedAt,
      "签发方" => strings.reviewIssuer,
      "法律编号" => strings.reviewLawId,
      "立法机构身份CID号" => strings.reviewLegislativeInstitutionCid,
      "付款网络" => strings.reviewPaymentNetwork,
      "新绑定账户" => strings.reviewNewLinkedAccount,
      "新清算行CID" => strings.reviewNewOffbankCid,
      "新域名" => strings.reviewNewDomain,
      "新端口" => strings.reviewNewPort,
      "新公钥" => strings.reviewNewPublicKey,
      "链下费率" => strings.reviewOffbankFeeRate,
      "新阈值" => strings.reviewNewThreshold,
      "节点编号" => strings.reviewNodeNumber,
      "一次性随机数" => strings.reviewNonce,
      "离线审阅范围" => strings.reviewOfflineReviewScope,
      "操作费付款说明" => strings.reviewOperationFeePayerDetails,
      "接收资产" => strings.reviewReceivingAsset,
      "充值套餐" => strings.reviewTopUpPackage,
      "付款金额" => strings.reviewPaymentAmount,
      "节点标识" => strings.reviewNodeIdentifier,
      "个人多签账户" => strings.uiPersonalMultiSignatureAccount,
      "平台" => strings.reviewPlatform,
      "动态编号" => strings.reviewPostId,
      "动态类型" => strings.reviewPostType,
      "上一部署编号" => strings.reviewPreviousDeploymentId,
      "发布产品" => strings.reviewProductToRelease,
      "持钥证明过期区块" => strings.reviewProofOfKeyExpiration,
      "持钥证明序号" => strings.reviewProofOfKeySequence,
      "提案编号" => strings.reviewProposalId,
      "提案发起岗位码" => strings.reviewProposerRoleCode,
      "省级代码" => strings.reviewProvinceCode,
      "省名称" => strings.reviewProvinceName,
      "MLS公钥" => strings.reviewMlsPublicKey,
      "原因" => strings.reviewReason,
      "本次申请随机摘要" => strings.reviewRequestNonceHash,
      "稳定币收款地址" => strings.reviewStablecoinRecipientAddress,
      "普通阈值" => strings.reviewRegularThreshold,
      "备注" => strings.uiNote,
      "居住地" => strings.reviewPlaceOfResidence,
      "节点域名" => strings.reviewNodeDomain,
      "节点端口" => strings.reviewNodePort,
      "行政区代码" => strings.reviewAdministrativeAreaCode,
      "目标服务器 IP" => strings.reviewTargetServerIpAddress,
      "充值服务来源" => strings.reviewTopUpServiceOrigin,
      "机构本国语言简称" => strings.reviewShortInstitutionNameIn,
      "机构英文简称" => strings.reviewShortInstitutionNameIn345,
      "机构中文简称" => strings.reviewShortInstitutionNameIn346,
      "签名公钥" => strings.reviewSigningPublicKey,
      "源码提交" => strings.reviewSourceCommit,
      "Runtime 规格版本" => strings.reviewRuntimeSpecVersion,
      "存储回执编号" => strings.reviewStorageReceiptId,
      "兑换手续费说明" => strings.reviewSwapFeeNotice,
      "登录系统" => strings.reviewSystem,
      "操作目标" => strings.reviewOperationTarget,
      "控制台任务编号" => strings.reviewConsoleTaskId,
      "投票票据类型" => strings.reviewVotingBallotType,
      "法律层级" => strings.reviewLawLevel,
      "法律标题" => strings.reviewLawTitle,
      "付款币种" => strings.reviewPaymentCurrency,
      "镇级代码" => strings.reviewTownCode,
      "交易格式版本" => strings.reviewTransactionFormatVersion,
      "转出数量" => strings.reviewAmountToSend,
      "转账笔数" => strings.reviewTransferCount,
      "转账手续费说明" => strings.reviewTransferFeeNotice,
      "完整转账清单" => strings.reviewCompleteListOfTransfers,
      "护照有效期" => strings.reviewPassportValidityPeriod,
      "安装包版本" => strings.reviewInstallerVersion,
      "版本标签" => strings.reviewVersionTag,
      "表决类型" => strings.reviewVoteType,
      "投票岗位码" => strings.reviewVoterRoleCode,
      "WASM哈希" => strings.reviewWasmHash,
      "保留账户（调用参数）" => strings.reviewKeepAccountAliveCall,
      "绿色仅表示动作已登记、载荷完整可解析及账户约束匹配，不表示链上状态、费用或到账结果已验证。" =>
        strings.reviewGreenIndicatesThatThe,
      "项目约定仅收0.1% LP费、不另收转账费；实际执行费率离线未核验。" =>
        strings.reviewTheProjectSpecifiesA,
      "由执行链按自身规则收取该链本币；具体费率和扣费金额离线未核验。" =>
        strings.reviewTheExecutingChainCharges,
      "签名动作和载荷内容不匹配" => strings.reviewTheSigningActionAnd,
      "签名载荷为空" => strings.reviewTheSigningPayloadIs,
      "签名请求已过期" => strings.reviewTheSigningRequestHas,
      "当前签名动作不允许只签哈希" => strings.reviewThisActionDoesNot,
      "二维码类型不正确" => strings.reviewTheQrCodeType,
      "二维码协议不正确" => strings.reviewTheQrCodeProtocol,
      "签名算法不受支持" => strings.reviewTheSigningAlgorithmIs,
      "签名动作缺少中文名称" => strings.reviewTheSigningActionLacks,
      "签名动作缺少载荷解码器" => strings.reviewTheSigningActionHas,
      "签名字段缺少中文名称" => strings.reviewTheSigningFieldLacks,
      "签名载荷无法解码" => strings.reviewTheSigningPayloadCould,
      "当前钱包不是本次请求指定的签名账户" => strings.reviewTheSelectedWalletIs,
      "未登记的签名动作" => strings.reviewTheSigningActionIs,
      "签名内容存在未翻译字段" => strings.reviewSomeSigningFieldsLack,
      "签名账户" => strings.reviewSigningAccount,
      "赞成" => strings.uiAgree,
      "反对" => strings.uiObject,
      "原生资产" => strings.reviewNativeAsset,
      "元" => strings.uiYuan547,
      "无" => strings.reviewNone,
      "报名条件" => strings.reviewEligibilityRequirements,
      "链上中国平台" => strings.reviewOnstatePlatform,
      "链上账户授权" => strings.reviewAuthorizeOnChainAccount,
      "{arg0}（最小单位）" => strings.reviewBaseUnits(values[0]),
      "该签名请求已处理" => strings.reviewThisSigningRequestHas,
      "扫码签名会话已满" => strings.reviewTooManyScanTo,
      "签名算法与二维码要求不一致" => strings.reviewTheSigningAlgorithmDoes,
      "私钥显示已取消" => strings.reviewPrivateKeyDisplayWas,
      "扫码签名已取消" => strings.reviewScanToSignWas,
      "签名请求已过期，请重新扫描" => strings.reviewThisSigningRequestHas407,
      "请扫描签名请求二维码" => strings.reviewScanASigningRequest,
      "所选账户没有本机签名私钥" => strings.reviewTheSelectedAccountHas,
      "签名请求已拒绝" => strings.reviewTheSigningRequestWas,
      "此签名请求的账户不在本机" => strings.reviewTheRequestedSigningAccount,
      "签名审阅尚未完成" => strings.reviewSignatureReviewIsIncomplete,
      "，备注：{arg0}" => strings.reviewMemo(values[0]),
      "第{arg0}笔\n收款地址：{arg1}\n金额：{arg2} {arg3}\n备注：{arg4}\n成功时手续费：{arg5} {arg6}" =>
        strings.reviewTransferRecipientAddressAmount(
          values[0],
          values[1],
          values[2],
          values[3],
          values[4],
          values[5],
          values[6],
        ),
      "{arg0} {arg1}（全部成功）" => strings.reviewIfAllSucceed(values[0], values[1]),
      "全部成功逐笔收费；任一笔失败，整批本金、手续费及分账回滚。" => strings.reviewFeesAreChargedFor,
      "各笔独立执行，失败不影响后续，仅成功项按原费率收费并逐笔分账。" =>
        strings.reviewTransfersExecuteIndependentlyAnd,
      "遇错停止，仅此前成功项收费，失败及未执行项不收费。" => strings.reviewTheBatchStopsAt,
      "仅转账成功收费，失败本金、手续费及分账一起回滚。" => strings.reviewAFeeIsCharged,
      "{arg0} 最小单位（精度未确定）" => strings.reviewBaseUnitsDecimalsUnknown(values[0]),
      "{arg0} {arg1}（{arg2} 最小单位，按本地登记精度{arg3}位）" =>
        strings.reviewBaseUnitsUsingDecimals(
          values[0],
          values[1],
          values[2],
          values[3],
        ),
      "{arg0} 最小单位（资产编号{arg1}，精度未确定）" => strings.reviewBaseUnitsAssetId(
        values[0],
        values[1],
      ),
      "本链外来资产编号{arg0}（币名和精度未确定）" => strings.reviewForeignAssetIdOn(values[0]),
      "执行链本币（创世哈希：{arg0}）" => strings.reviewNativeCurrencyOfThe(values[0]),
      "发行链：{arg0}" => strings.reviewIssuingChain(values[0]),
      "{arg0} · {arg1}（本地登记）" => strings.reviewLocalRegistry(
        values[0],
        values[1],
      ),
      "未匹配本地登记：{arg0}" => strings.reviewNoMatchingLocalRegistry(values[0]),
      "{arg0}（{arg1}，本地登记）" => strings.reviewLocalRegistry428(
        values[0],
        values[1],
      ),
      "{arg0}（Unix毫秒：{arg1}）" => strings.reviewUnixMilliseconds(
        values[0],
        values[1],
      ),
      "{arg0}（Unix毫秒，超出日期显示范围）" => strings.reviewUnixMillisecondsOutsideThe(
        values[0],
      ),
      "签名管理员钱包" => strings.reviewSigningAdministratorWallet,
      "{arg0}.00 公民币" => strings.reviewCitizencoin(values[0]),
      "{arg0} {arg1}（{arg2} 分）" => strings.reviewCents(
        values[0],
        values[1],
        values[2],
      ),
      "{arg0} {arg1} {arg2}（{arg3} 分）" => strings.reviewCents434(
        values[0],
        values[1],
        values[2],
        values[3],
      ),
      "个人多签" => strings.uiMultipleSignaturesForIndividuals,
      "公权机构" => strings.uiPublicInstitutions,
      "私权机构" => strings.reviewPrivateInstitution,
      "机构 {arg0}" => strings.reviewInstitution(values[0]),
      "正常" => strings.reviewActive,
      "注销" => strings.reviewDeregistered,
      "男" => strings.reviewMale,
      "女" => strings.reviewFemale,
      "{arg0} 至 {arg1}" => strings.reviewTo(values[0], values[1]),
      "执行链" => strings.reviewExecutingChain,
      "设置完整地址" => strings.reviewSetFullAddress,
      "删除完整地址" => strings.reviewRemoveFullAddress,
      "公文" => strings.reviewOfficialDocument,
      "文章" => strings.uiArticle,
      "视频" => strings.reviewVideo,
      "冻结" => strings.reviewFreeze,
      "解冻" => strings.reviewUnfreeze,
      "授权有效期至" => strings.reviewAuthorizationExpiresAt,
      "资料待完善" => strings.reviewProfileIncomplete,
      "签名账户格式无效" => strings.reviewTheSigningAccountFormat,
      "签名请求指定的账户与所选账户不一致" => strings.reviewTheSelectedAccountDiffers,
      "登录签名请求无效" => strings.reviewTheSignInSigning,
      "占号/换绑授权模板无效" => strings.reviewTheCidReservationOr,
      "无效 CC58 账户或编号" => strings.reviewInvalidCcAccountOr,
      "扫码签名失败，请重新扫描" => strings.reviewScanToSignFailed,
      "签名请求与当前会话不一致" => strings.reviewTheSigningRequestDoes,
      "冷签缺少扫码页面上下文，已拒绝签名" => strings.reviewSigningRefusedTheOffline,
      "签名已取消" => strings.reviewSigningWasCanceled,
      "{arg0} 的链上公民付账户" => strings.reviewOnChainPayAccount(values[0]),
      _ => message.replaceAllMapped(RegExp(r'\{arg(\d+)\}'), (match) {
        final index = int.parse(match[1]!);
        return index < values.length ? values[index] : match[0]!;
      }),
    };
  }

  static Locale parseTag(String value) {
    final parts = value.split('-');
    if (!RegExp(r'^[a-z]{2,3}$').hasMatch(parts.first)) {
      throw FormatException('Invalid locale tag', value);
    }
    String? script, region;
    for (final part in parts.skip(1)) {
      if (script == null && RegExp(r'^[A-Z][a-z]{3}$').hasMatch(part)) {
        script = part;
      } else if (region == null &&
          RegExp(r'^(?:[A-Z]{2}|[0-9]{3})$').hasMatch(part)) {
        region = part;
      } else {
        throw FormatException('Invalid locale tag', value);
      }
    }
    return Locale.fromSubtags(
      languageCode: parts.first,
      scriptCode: script,
      countryCode: region,
    );
  }

  static Locale resolveDeviceLocales(List<Locale> preferences) {
    final supported = supportedLocales;
    if (!preferences.any(
      (locale) =>
          supported.any((entry) => entry.languageCode == locale.languageCode),
    )) {
      return const Locale('en');
    }
    return basicLocaleListResolution(preferences, supported);
  }

  static String countryOf(Locale locale) {
    final region = locale.countryCode;
    if (region != null && RegExp(r'^[A-Z]{2}$').hasMatch(region)) return region;
    if (locale.languageCode == 'zh') {
      return locale.scriptCode == 'Hant' ? 'TW' : 'CN';
    }
    return flagCountries[locale.languageCode] ?? (throw StateError('语言旗帜未定义'));
  }
}
