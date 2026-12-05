//! 实现Substrate节点命令行身份及各子命令运行分派。 / Realize the command line identity of the Substrate node and the execution distribution of each sub-command.

#![allow(clippy::result_large_err)]
#[cfg(feature = "runtime-benchmarks")]
use crate::benchmarks::inherent_benchmark_data;
use crate::cli::Cli;
#[cfg(feature = "runtime-benchmarks")]
use frame_benchmarking_cli::BenchmarkCmd;
#[cfg(feature = "runtime-benchmarks")]
use frame_benchmarking_cli::ExtrinsicFactory;
#[cfg(feature = "runtime-benchmarks")]
use frame_benchmarking_cli::SUBSTRATE_REFERENCE_HARDWARE;
use primitives::core_const::WEBSITE;
use primitives::core_const::{CC58_FORMAT, CHAIN_ID};
use runtime::Block;
#[cfg(feature = "runtime-benchmarks")]
use runtime::EXISTENTIAL_DEPOSIT;
use sc_cli::SubstrateCli;
use sc_service::PartialComponents;
use sp_core::crypto::set_default_cc58_version;
use sp_core::crypto::Cc58AddressFormat;
#[cfg(feature = "runtime-benchmarks")]
use sp_keyring::Sr25519Keyring;

impl SubstrateCli for Cli {
    fn impl_name() -> String {
        "Substrate Node".into()
    }

    fn impl_version() -> String {
        nodecontrol::rpc::NODE_VERSION.to_owned()
    }

    fn description() -> String {
        env!("CARGO_PKG_DESCRIPTION").into()
    }

    fn author() -> String {
        env!("CARGO_PKG_AUTHORS").into()
    }

    fn support_url() -> String {
        WEBSITE.into()
    }

    fn copyright_start_year() -> i32 {
        2017
    }

    fn load_spec(&self, id: &str) -> Result<Box<dyn sc_service::ChainSpec>, String> {
        Ok(match id {
            // Substrate CLI 的 benchmark 默认传入 dev/local/staging 等内置别名。 / The benchmark of Substrate CLI defaults to built-in aliases such as dev/local/staging.
            // CitizenChain 不维护独立临时 dev genesis,这些别名统一落到冻结 chainspec。 / CitizenChain does not maintain independent temporary dev genesis, and these aliases are uniformly frozen chainspec.
            "" | CHAIN_ID | "dev" | "local" | "staging" => Box::new(crate::chain::chain_config()?),
            // 仅供本机 clean-run / bake 流程导出隔离 fresh plain chainspec 使用。 / Only for the local clean-run / bake process export isolation fresh plain chainspec.
            "citizenchain-fresh" => Box::new(crate::chain::fresh_genesis_config()?),
            path => Box::new(crate::chain::chain_config_from_bytes(
                &std::fs::read(path).map_err(|error| format!("读取链规 {path} 失败: {error}"))?,
            )?),
        })
    }
}

/// 解析并执行命令行参数。 / Parse and run command line arguments
pub fn run() -> sc_cli::Result<()> {
    // 统一 CLI/chain-spec 序列化时的地址显示前缀，避免默认回落到 42。 / Unify the address display prefix when serializing CLI/chain-spec to avoid defaulting back to 42.
    set_default_cc58_version(Cc58AddressFormat::custom(CC58_FORMAT));

    let mut cli = crate::cli::Cli::parse_archive_from(std::env::args_os())
        .unwrap_or_else(|error| error.exit());
    if cli.subcommand.is_none() {
        cli.prepare_run_paths().map_err(sc_cli::Error::Input)?;
    }
    let pool_type_explicit =
        std::env::args().any(|arg| arg == "--pool-type" || arg.starts_with("--pool-type="));
    if !pool_type_explicit {
        // 当前本链普通节点默认不需要 fork-aware 多视图交易池。 / At present, the ordinary node of this chain does not need the fork-aware multi-view trading pool by default.
        // 上游 fork-aware 后台子任务在本链 fresh/普通启动场景会提前结束并触发 / The upstream fork-aware background sub-task in this chain fresh/ordinary startup scenario will end and trigger in advance.
        // `txpool-background` essential task 关闭服务；默认固定为更稳定的 SingleState。 / `txpool-background` essential task shuts down the service; the default is fixed to a more stable SingleState.
        cli.run.pool_config.pool_type = sc_cli::TransactionPoolType::SingleState;
    }

    match &cli.subcommand {
        Some(crate::cli::Subcommand::CrosschainRelay {
            rpc,
            once,
            interval_secs,
        }) => {
            exchange::transfer::delivery::relay(rpc, *once, *interval_secs).map_err(sc_cli::Error::Input)
        }
        Some(crate::cli::Subcommand::Exchange(cmd)) => cmd.run().map_err(sc_cli::Error::Input),
        Some(crate::cli::Subcommand::Crosschain(cmd)) => cmd.run().map_err(sc_cli::Error::Input),
        Some(crate::cli::Subcommand::Key(cmd)) => {
            if let Some(output) = &cli.node_key_output {
                return crate::cli::generate_node_key(output).map_err(sc_cli::Error::Input);
            }
            if let sc_cli::KeySubcommand::Insert(insert) = cmd {
                let mut insert = insert.clone();
                if insert.keystore_params.keystore_path.is_none() {
                    let base = insert
                        .shared_params
                        .base_path()?
                        .map(|p| p.path().to_path_buf())
                        .unwrap_or(
                            nodedesktop::security::default_data_root()
                                .map_err(sc_cli::Error::Input)?,
                        );
                    let spec = cli
                        .load_spec(&insert.shared_params.chain_id(insert.shared_params.is_dev()))?;
                    insert.keystore_params.keystore_path = Some(
                        nodedesktop::security::chain_data_dir(&base, spec.id())
                            .map_err(sc_cli::Error::Input)?
                            .join("keystore"),
                    );
                }
                let _directory = private::Directory::open(
                    insert.keystore_params.keystore_path.as_ref().unwrap(),
                    true,
                )
                .map_err(sc_cli::Error::Input)?;
                insert.run(&cli)
            } else {
                cmd.run(&cli)
            }
        }
        Some(crate::cli::Subcommand::CheckBlock(cmd)) => {
            let (runner, _lease) = cli.chain_runner(cmd)?;
            runner.async_run(|config| {
                let PartialComponents {
                    client,
                    task_manager,
                    import_queue,
                    ..
                } = crate::service::new_partial(&config)?;
                Ok((cmd.run(client, import_queue), task_manager))
            })
        }
        Some(crate::cli::Subcommand::ExportChainSpec(cmd)) => {
            let chain_spec = cli.load_spec(&cmd.chain)?;
            if !cmd.raw && cmd.chain != "citizenchain-fresh" {
                // 正式导出原样交付唯一JSON，包含创世code及同步锚。 / Export the complete original canonical document.
                let bytes = match cmd.chain.as_str() {
                    "" | "dev" | "local" | "staging" => chains::country_bytes(primitives::cid::code::country_code_text(&primitives::cid::code::COUNTRY_CODE).ok_or_else(||sc_cli::Error::Input("编译国家代码无效".into()))?).map_err(sc_cli::Error::Input)?.to_vec(),
                    id if id == CHAIN_ID => chains::country_bytes(primitives::cid::code::country_code_text(&primitives::cid::code::COUNTRY_CODE).ok_or_else(||sc_cli::Error::Input("编译国家代码无效".into()))?).map_err(sc_cli::Error::Input)?.to_vec(),
                    path => std::fs::read(path)?,
                };
                if let Some(path) = &cmd.output { std::fs::write(path, bytes)?; }
                else { std::io::Write::write_all(&mut std::io::stdout(), &bytes)?; }
                Ok(())
            } else { cmd.run(chain_spec) }
        }
        Some(crate::cli::Subcommand::ExportBlocks(cmd)) => {
            let (runner, _lease) = cli.chain_runner(cmd)?;
            runner.async_run(|config| {
                let PartialComponents {
                    client,
                    task_manager,
                    ..
                } = crate::service::new_partial(&config)?;
                Ok((cmd.run(client, config.database), task_manager))
            })
        }
        Some(crate::cli::Subcommand::ExportState(cmd)) => {
            let (runner, _lease) = cli.chain_runner(cmd)?;
            runner.async_run(|config| {
                let PartialComponents {
                    client,
                    task_manager,
                    ..
                } = crate::service::new_partial(&config)?;
                Ok((cmd.run(client, config.chain_spec), task_manager))
            })
        }
        Some(crate::cli::Subcommand::ImportBlocks(cmd)) => {
            let (runner, _lease) = cli.chain_runner(cmd)?;
            runner.async_run(|config| {
                let PartialComponents {
                    client,
                    task_manager,
                    import_queue,
                    ..
                } = crate::service::new_partial(&config)?;
                Ok((cmd.run(client, import_queue), task_manager))
            })
        }
        Some(crate::cli::Subcommand::PurgeChain(cmd)) => {
            let (runner, _lease) = cli.chain_runner(cmd)?;
            runner.sync_run(|config| {
                use std::io::Write;
                let path = config
                    .database
                    .path()
                    .ok_or_else(|| sc_cli::Error::Input("无账本目录".into()))?;
                if !cmd.yes {
                    print!("将删除国别目录 {:?} 内的full、canon、pruned账本（当前所选 {:?}），保留钱包、密钥和P2P数据。继续？[y/N]: ", config.data_path, path);
                    std::io::stdout().flush()?;
                    let mut answer = String::new();
                    std::io::stdin().read_line(&mut answer)?;
                    if !matches!(answer.trim(), "y" | "Y") {
                        return Ok(());
                    }
                }
                _lease
                    .directory
                    .clear_ledger()
                    .map_err(sc_cli::Error::Input)
            })
        }
        Some(crate::cli::Subcommand::Revert(cmd)) => {
            let (runner, _lease) = cli.chain_runner(cmd)?;
            runner.async_run(|config| {
                let PartialComponents {
                    client,
                    task_manager,
                    backend,
                    ..
                } = crate::service::new_partial(&config)?;
                Ok((cmd.run(client, backend, None), task_manager))
            })
        }
        #[cfg(feature = "runtime-benchmarks")]
        Some(crate::cli::Subcommand::Benchmark(cmd)) => {
            let (runner, _lease) = cli.chain_runner(cmd)?;

            runner.sync_run(|config| {
                // 此分支必须由客户端处理，因为客户端决定支持哪些子命令。
                // This switch needs to be in the client, since the client decides
                // which sub-commands it wants to support.
                match cmd {
                    BenchmarkCmd::Pallet(cmd) => cmd
                        .run_with_spec::<sp_runtime::traits::HashingFor<Block>, ()>(Some(
                            config.chain_spec,
                        )),
                    BenchmarkCmd::Block(cmd) => {
                        let PartialComponents { client, .. } =
                            crate::service::new_partial(&config)?;
                        cmd.run(client)
                    }
                    BenchmarkCmd::Storage(cmd) => {
                        let PartialComponents {
                            client, backend, ..
                        } = crate::service::new_partial(&config)?;
                        let db = backend.expose_db();
                        let storage = backend.expose_storage();
                        let shared_cache = backend.expose_shared_trie_cache();

                        cmd.run(config, client, db, storage, shared_cache)
                    }
                    BenchmarkCmd::Overhead(cmd) => {
                        let PartialComponents { client, .. } =
                            crate::service::new_partial(&config)?;
                        let ext_builder = crate::benchmarks::RemarkBuilder::new(client.clone());

                        cmd.run(
                            config.chain_spec.name().into(),
                            client,
                            inherent_benchmark_data()?,
                            Vec::new(),
                            &ext_builder,
                            false,
                        )
                    }
                    BenchmarkCmd::Extrinsic(cmd) => {
                        let PartialComponents { client, .. } =
                            crate::service::new_partial(&config)?;
                        // 注册 System::remark 与普通带备注转账 benchmark 构造器。 / Register System::remark and ordinary transfer benchmark constructor with notes.
                        let ext_factory = ExtrinsicFactory(vec![
                            Box::new(crate::benchmarks::RemarkBuilder::new(client.clone())),
                            Box::new(crate::benchmarks::TransferWithRemarkBuilder::new(
                                client.clone(),
                                Sr25519Keyring::Alice.to_account_id(),
                                EXISTENTIAL_DEPOSIT,
                            )),
                        ]);

                        cmd.run(client, inherent_benchmark_data()?, Vec::new(), &ext_factory)
                    }
                    BenchmarkCmd::Machine(cmd) => {
                        cmd.run(&config, SUBSTRATE_REFERENCE_HARDWARE.clone())
                    }
                }
            })
        }
        Some(crate::cli::Subcommand::ChainInfo(cmd)) => {
            let (runner, _lease) = cli.chain_runner(cmd)?;
            runner.sync_run(|config| cmd.run::<Block>(&config))
        }
        None => {
            let mining_threads = cli.mining_threads.unwrap_or_else(|| {
                std::thread::available_parallelism()
                    .map(|n| n.get())
                    .unwrap_or(1)
            });
            let gpu_device = if cli.no_gpu {
                None
            } else {
                Some(cli.gpu_device.unwrap_or(0))
            };
            let (runner, _lease) = cli.chain_runner(&cli.run)?;
            // CLI节点是独立进程，锁由OS在进程退出时释放，覆盖SDK超时清理及panic。 / Keep the node lease until process exit, including SDK timed cleanup and panic.
            std::mem::forget(_lease);
            // 固定使用 libp2p 后端承载 WSS；P2P 身份由 Noise 固定 peer ID 验证。 / Fixed use libp2p back-end to carry WSS; P2P identity is verified by Noise fixed peer ID.
            // 把清算行 CLI 参数透传给 service::new_full / Transfer the CLI parameters of the clearing line to service::new_full
            let bank_cid = cli.bank_cid.clone();
            let bank_role = cli.bank_role.clone();
            let clearing_bank_password = cli.clearing_bank_password.clone();
            let reserve_interval_secs = cli.reserve_interval_secs;
            runner.run_node_until_exit(|config| async move {
                crate::service::new_full(
                    config,
                    mining_threads,
                    gpu_device,
                    None,
                    None,
                    bank_cid,
                    bank_role,
                    clearing_bank_password,
                    reserve_interval_secs,
                )
                .map_err(sc_cli::Error::Service)
            })
        }
    }
}
