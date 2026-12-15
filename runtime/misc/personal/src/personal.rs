//! 冻结成员并处理个人操作的签署、到期及重试。 / Freeze members and handle personal approvals, expiry and retries.

use crate::weights::WeightInfo;
use crate::*;
use frame_support::{traits::GetStorageVersion, weights::WeightMeter};
use sp_runtime::traits::{One, SaturatedConversion, Saturating};

impl<T: Config> Pallet<T> {
    pub(crate) fn operation_weight() -> Weight {
        let count = T::MaxPersonalAccountAdmins::get();
        <T as Config>::WeightInfo::propose_create(count)
            .max(<T as Config>::WeightInfo::propose_admin_set_change(count))
            .max(<T as Config>::WeightInfo::propose_close())
            .saturating_add(<T as Config>::WeightInfo::terminal_callback())
    }

    pub(crate) fn review(call: Call<T>) -> Result<Review, DispatchError> {
        // 确认签署的内容可以由离线钱包完整解码。 / Confirmation bytes are fully reviewable by an offline wallet.
        call.encode()
            .try_into()
            .map_err(|_| Error::<T>::IncompleteParameters.into())
    }

    pub(crate) fn start_operation(
        proposer: &T::AccountId,
        account_id: &T::AccountId,
        members: Vec<T::AccountId>,
        threshold: u32,
        action: ActionOf<T>,
        review: Review,
    ) -> Result<u128, DispatchError> {
        ensure!(
            Self::on_chain_storage_version() == STORAGE_VERSION,
            Error::<T>::StorageNotReady
        );
        let members: MembersOf<T> = members
            .try_into()
            .map_err(|_| Error::<T>::InvalidAdminsLen)?;
        ensure!(
            (1..=members.len() as u32).contains(&threshold),
            Error::<T>::InvalidThreshold
        );
        let first = members
            .iter()
            .position(|member| member == proposer)
            .ok_or(Error::<T>::PermissionDenied)?;
        let configuration = matches!(&action, Action::Configure(_));
        ensure!(
            !ConfigurationLock::<T>::contains_key(account_id),
            Error::<T>::ConfigurationConflict
        );
        ensure!(
            !configuration || ActiveOperations::<T>::get(account_id).is_empty(),
            Error::<T>::ConfigurationConflict
        );

        // 新操作编号与旧投票编号分域，保留现有客户端的 u128 读取。 / Separate operation ids from old voting ids while retaining u128 clients.
        let id = NextOperation::<T>::get().max(1u128 << 127);
        let next = id.checked_add(1).ok_or(Error::<T>::TooManyOperations)?;
        ActiveOperations::<T>::try_mutate(account_id, |active| {
            active
                .try_push(id)
                .map_err(|_| Error::<T>::TooManyOperations)
        })?;
        if configuration {
            ConfigurationLock::<T>::insert(account_id, id);
        }
        NextOperation::<T>::put(next);
        let now = frame_system::Pallet::<T>::block_number();
        let duration: BlockNumberFor<T> =
            primitives::count_const::VOTING_DURATION_BLOCKS.saturated_into();
        let expires_at = now.saturating_add(duration);
        let status = if threshold == 1 {
            OperationStatus::Ready
        } else {
            OperationStatus::Signing
        };
        let scheduled_at = if status == OperationStatus::Ready {
            now.saturating_add(One::one())
        } else {
            expires_at.saturating_add(One::one())
        };
        Deadlines::<T>::insert(Self::deadline_key(scheduled_at, id), ());
        Operations::<T>::insert(
            id,
            Operation {
                account_id: account_id.clone(),
                members,
                threshold,
                action,
                review,
                approvals: 1u64 << first,
                rejections: 0,
                status,
                expires_at,
                scheduled_at,
                retries: 0,
                generation: AccountGenerations::<T>::get(account_id),
            },
        );
        Self::deposit_event(Event::Confirmed {
            proposal_id: id,
            who: proposer.clone(),
            approve: true,
        });
        Ok(id)
    }

    pub(crate) fn confirm_operation(
        who: T::AccountId,
        id: u128,
        review: &[u8],
        approve: bool,
    ) -> DispatchResult {
        with_storage_layer(|| {
            let mut operation =
                Operations::<T>::get(id).ok_or(Error::<T>::ProposalActionNotFound)?;
            ensure!(
                operation.status == OperationStatus::Signing,
                Error::<T>::InvalidLifecycleScope
            );
            let now = frame_system::Pallet::<T>::block_number();
            ensure!(now <= operation.expires_at, Error::<T>::OperationExpired);
            ensure!(
                operation.review.as_slice() == review,
                Error::<T>::ReviewMismatch
            );
            let position = operation
                .members
                .iter()
                .position(|member| member == &who)
                .ok_or(Error::<T>::PermissionDenied)?;
            let bit = 1u64 << position;
            ensure!(
                (operation.approvals | operation.rejections) & bit == 0,
                Error::<T>::AlreadyConfirmed
            );
            if approve {
                operation.approvals |= bit;
            } else {
                operation.rejections |= bit;
            }
            Self::deposit_event(Event::Confirmed {
                proposal_id: id,
                who,
                approve,
            });

            if operation.approvals.count_ones() >= operation.threshold {
                operation.status = OperationStatus::Ready;
                Self::schedule(id, &mut operation, now.saturating_add(One::one()));
            } else if operation.members.len() as u32 - operation.rejections.count_ones()
                < operation.threshold
            {
                return Self::finish(id, operation, OperationStatus::Rejected);
            }
            Operations::<T>::insert(id, operation);
            Ok(())
        })
    }

    pub(crate) fn expire_operation(id: u128) -> DispatchResult {
        with_storage_layer(|| {
            let operation = Operations::<T>::get(id).ok_or(Error::<T>::ProposalActionNotFound)?;
            ensure!(
                operation.status == OperationStatus::Signing,
                Error::<T>::InvalidLifecycleScope
            );
            ensure!(
                frame_system::Pallet::<T>::block_number() > operation.expires_at,
                Error::<T>::NotExpired
            );
            Self::finish(id, operation, OperationStatus::Rejected)
        })
    }

    pub(crate) fn retry_operation(
        who: T::AccountId,
        id: u128,
        review: Option<&[u8]>,
    ) -> DispatchResult {
        with_storage_layer(|| {
            let mut operation =
                Operations::<T>::get(id).ok_or(Error::<T>::ProposalActionNotFound)?;
            ensure!(
                operation.members.contains(&who),
                Error::<T>::PermissionDenied
            );
            ensure!(
                operation.status == OperationStatus::Retry,
                Error::<T>::NotRetryable
            );
            let Some(review) = review else {
                return Self::finish(id, operation, OperationStatus::Failed);
            };
            ensure!(
                operation.review.as_slice() == review,
                Error::<T>::ReviewMismatch
            );
            ensure!(
                frame_system::Pallet::<T>::block_number() <= operation.expires_at,
                Error::<T>::OperationExpired
            );
            operation.retries = operation.retries.saturating_add(1);
            Self::execute_operation(id, operation)
        })
    }

    fn execute_operation(id: u128, mut operation: OperationOf<T>) -> DispatchResult {
        if operation.generation != AccountGenerations::<T>::get(&operation.account_id) {
            return Self::finish(id, operation, OperationStatus::Failed);
        }

        let result = with_storage_layer(|| match operation.action.clone() {
            Action::Create(action, threshold) => {
                crate::execute::execute_create_with_finalizer::<T>(id, &action, threshold)
            }
            Action::Configure(action) => Self::try_execute_set_change_from_action(id, action),
            Action::Transfer {
                account_id,
                beneficiary_account_id,
                amount,
                remark,
                ..
            } => Self::execute_transfer(id, &account_id, &beneficiary_account_id, amount, &remark),
            Action::Close(action) => crate::execute::execute_close_with_finalizer::<T>(id, &action),
        });
        if result.is_ok() {
            if matches!(&operation.action, Action::Create(..)) {
                AccountGenerations::<T>::insert(&operation.account_id, id);
            }
            return Self::finish(id, operation, OperationStatus::Executed);
        }

        if let Action::Transfer { account_id, .. } = &operation.action {
            Self::deposit_event(Event::TransferExecutionFailed {
                proposal_id: id,
                funding_account_id: account_id.clone(),
            });
            if operation.retries < 3 {
                if operation.status == OperationStatus::Ready {
                    operation.status = OperationStatus::Retry;
                    let grace: BlockNumberFor<T> = 21_600u32.saturated_into();
                    let deadline = frame_system::Pallet::<T>::block_number().saturating_add(grace);
                    operation.expires_at = deadline;
                    Self::schedule(id, &mut operation, deadline);
                }
                Operations::<T>::insert(id, operation);
                return Ok(());
            }
        }
        Self::finish(id, operation, OperationStatus::Failed)
    }

    fn finish(id: u128, mut operation: OperationOf<T>, status: OperationStatus) -> DispatchResult {
        if status != OperationStatus::Executed {
            match &operation.action {
                Action::Create(action, _) => {
                    crate::execute::cleanup_pending_create::<T>(
                        id,
                        action,
                        status == OperationStatus::Rejected,
                    )?;
                    if status == OperationStatus::Failed {
                        Self::deposit_event(Event::CreateExecutionFailed {
                            proposal_id: id,
                            account_id: action.account_id.clone(),
                        });
                    }
                }
                Action::Close(action) => {
                    if PendingCloseProposal::<T>::get(&action.account_id) == Some(id) {
                        PendingCloseProposal::<T>::remove(&action.account_id);
                    }
                    if status == OperationStatus::Failed {
                        Self::deposit_event(Event::CloseExecutionFailed {
                            proposal_id: id,
                            account_id: action.account_id.clone(),
                        });
                    }
                }
                Action::Configure(_) if status == OperationStatus::Failed => {
                    Self::deposit_event(Event::AdminSetChangeExecutionFailed { proposal_id: id });
                }
                _ => (),
            }
        }
        ActiveOperations::<T>::mutate_exists(&operation.account_id, |active| {
            if let Some(ids) = active {
                ids.retain(|active_id| *active_id != id);
                if ids.is_empty() {
                    *active = None;
                }
            }
        });
        if ConfigurationLock::<T>::get(&operation.account_id) == Some(id) {
            ConfigurationLock::<T>::remove(&operation.account_id);
        }
        let retention: BlockNumberFor<T> =
            (90u32 * primitives::count_const::BLOCKS_PER_DAY).saturated_into();
        let cleanup = frame_system::Pallet::<T>::block_number().saturating_add(retention);
        operation.status = status;
        Self::schedule(id, &mut operation, cleanup);
        Operations::<T>::insert(id, operation);
        Self::deposit_event(Event::OperationFinished {
            proposal_id: id,
            status,
        });
        Ok(())
    }

    fn schedule(id: u128, operation: &mut OperationOf<T>, at: BlockNumberFor<T>) {
        Deadlines::<T>::remove(Self::deadline_key(operation.scheduled_at, id));
        operation.scheduled_at = at;
        Deadlines::<T>::insert(Self::deadline_key(at, id), ());
    }

    fn deadline_key(block: BlockNumberFor<T>, id: u128) -> [u8; 32] {
        let mut key = [0; 32];
        key[..16].copy_from_slice(&block.saturated_into::<u128>().to_be_bytes());
        key[16..].copy_from_slice(&id.to_be_bytes());
        key
    }

    pub(crate) fn service_operations(now: BlockNumberFor<T>) -> Weight {
        let mut meter = WeightMeter::with_limit(T::MaintenanceBudget::get());
        let bound = Self::deadline_key(now, u128::MAX);
        while meter.try_consume(T::DbWeight::get().reads(1)).is_ok() {
            let Some(key) = Deadlines::<T>::iter_keys().next() else {
                break;
            };
            if key > bound || meter.try_consume(Self::operation_weight()).is_err() {
                break;
            }
            let mut index = [0; 16];
            index.copy_from_slice(&key[16..]);
            let id = u128::from_be_bytes(index);
            let Some(operation) = Operations::<T>::get(id) else {
                Deadlines::<T>::remove(key);
                continue;
            };
            let result = with_storage_layer(|| match operation.status {
                OperationStatus::Signing => Self::finish(id, operation, OperationStatus::Rejected),
                OperationStatus::Ready => Self::execute_operation(id, operation),
                OperationStatus::Retry => Self::finish(id, operation, OperationStatus::Failed),
                _ => {
                    Operations::<T>::remove(id);
                    Deadlines::<T>::remove(key);
                    Ok(())
                }
            });
            if result.is_err() {
                // 延后一块重试清理，其他已到期操作仍能处理。 / Defer failed cleanup while allowing other due operations.
                Operations::<T>::mutate(id, |entry| {
                    if let Some(record) = entry {
                        Self::schedule(id, record, now.saturating_add(One::one()));
                    }
                });
            }
        }
        meter.consumed()
    }
}
