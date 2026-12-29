<!-- readme-language-menu:start -->
<div align="right">
<p>
<img src="../../readme/language.svg" width="18" height="18" alt="Idioma"> <a href="../../../README.md" lang="zh-CN" hreflang="zh-CN">简体中文</a> · <a href="../zh-TW/README.md" lang="zh-TW" hreflang="zh-TW">繁體中文</a> · <a href="../en/README.md" lang="en" hreflang="en">English</a> · <a href="../de/README.md" lang="de" hreflang="de">Deutsch</a> · <a href="../fr/README.md" lang="fr" hreflang="fr">Français</a> · <a href="../ja/README.md" lang="ja" hreflang="ja">日本語</a> · <a href="../ko/README.md" lang="ko" hreflang="ko">한국어</a> · <a href="../hi/README.md" lang="hi" hreflang="hi">हिन्दी</a> · <a href="../th/README.md" lang="th" hreflang="th">ไทย</a> · <a href="../id/README.md" lang="id" hreflang="id">Bahasa Indonesia</a> · <a href="../ar/README.md" lang="ar" hreflang="ar">العربية</a> · <a href="../es/README.md" lang="es" hreflang="es"><strong>Español ✓</strong></a> · <a href="../it/README.md" lang="it" hreflang="it">Italiano</a> · <a href="../pt/README.md" lang="pt" hreflang="pt">Português</a> · <a href="../ru/README.md" lang="ru" hreflang="ru">Русский</a> · <a href="../tr/README.md" lang="tr" hreflang="tr">Türkçe</a> · <a href="../vi/README.md" lang="vi" hreflang="vi">Tiếng Việt</a>
</p>
</div>
<!-- readme-language-menu:end -->

<p align="center">
  <img src="../../../assets/readme/citizenchain.png" width="104" alt="Logotipo CitizenChain">
</p>

# Cadena Ciudadana · CitizenChain

**los ciudadanos participan en la gobernanza, las reglas se implementan mediante protocolos y se logra una interoperabilidad de activos verificable entre cadenas nacionales independientes.**

CitizenChain es un proyecto blockchain soberano de código abierto para ciudadanía, moneda digital y gobernanza pública. Escribe identidades personales e institucionales, permisos laborales, votación de propuestas, emisión de activos y reglas de transacciones en el protocolo en cadena, y proporciona entradas de procesamiento reales a través de nodos y banco de trabajo institucional.

Basado en el concepto de "los ciudadanos construyen el país y los ciudadanos gobiernan el país", el libro blanco de China Chain propone el objetivo de construir una República Federal de la Nación China libre y democrática. Los países pueden bifurcar, mantener y publicar de forma independiente su propio CitizenChain, establecer áreas administrativas, instituciones, reglas de votación, moneda y tarifas de acuerdo con sus propios sistemas nacionales, y conectar otras cadenas nacionales a través de protocolos compatibles.

[empezar](#start) · [Despliegue de nodos](#deploy) · [Crea tu propio país CitizenChain](#national) · [Arquitectura técnica](#architecture) · [Navegación de documentos](#docs)

> Este README presenta las capacidades del código fuente del almacén actual. Los servicios reales disponibles dependen del paquete de instalación, el tiempo de ejecución en ejecución, la versión de billetera compatible y el estado de activación en cadena. El lanzamiento del software del nodo y la actualización de los protocolos en cadena se llevan a cabo por separado.

![OnState gestiona el negocio a través de nodos, los nodos gestionan la red y la verificación, y los entornos de ejecución ejecutan reglas en cadena; La aplicación móvil de soporte, la cartera fría y el SDK son independientes](architecture.svg)

## Comienza con tu propósito

| ¿Qué quieres hacer? | por donde empezar |
|---|---|
| Utilice su billetera, transfiera, verifique activos y negocie | [Descargue el nodo de instalación y empiece](#start); para el terminal móvil, consulte también [CitizenApp](https://github.com/crcfrcn/citizenapp) |
| Participar en la sincronización de la red, guardar el historial o minar. | [Ejecutar un nodo](#deploy) |
| Tramitar el registro, organización, cargo o propuesta de negocio. | [Entra OnState](#onstate) |
| Emitir e implementar el CitizenChain del país | [Proceso de despliegue en cadena nacional](#national) |
| Comprender la filosofía, el sistema monetario y las reglas de gobernanza. | [Lee el documento técnico](../../../CitizenChainWhitepaper.md) |
| Desarrollar nodos, módulos on-chain o negocios institucionales | [Ver arquitectura y división de código fuente](#architecture) |

## ¿Qué quiere lograr CitizenChain?

| objetivo | como lograr |
|---|---|
| Brinde a los ciudadanos una identidad verificable en cadena | Utilice CID para identificar personas e instituciones y mantener la relación vinculante entre las calificaciones de identidad y las cuentas de firma. |
| Que las decisiones públicas se lleven a cabo según reglas abiertas | El motor de votación compartido maneja propuestas, calificaciones, instantáneas de población, conteo de votos y avance de etapa, y el módulo de negocios ejecuta los asuntos después de aprobar. |
| Permitir que la organización tenga límites de autorización claros | Determine la autoridad en función de la institución, el puesto, el puesto válido y la cuenta de firma actual, y administre múltiples firmas de instituciones públicas, instituciones privadas e individuos respectivamente. |
| Hacer verificables las operaciones de emisión y financiación de divisas | Runtime ejecuta reglas de emisión, destrucción, tarifas, reservas y transferencia, y los usuarios consultan los resultados en la cadena. |
| Mantener la independencia de cada país y lograr la interoperabilidad de los activos. | Cada país tiene libros de contabilidad independientes y una gobernanza independiente, y los mensajes de activos entre cadenas se verifican mediante el registro CC58, la certificación de finalidad y la certificación de estado. |
| Proteja la información de identidad y las claves privadas de la cuenta | La oficina de registro mantiene archivos completos de nombres reales y registra el estado de identidad necesario en la cadena; la clave privada es gestionada por el dispositivo de firma correspondiente |

La moneda local de China Chain es **GMB**, que actualmente se muestra en yuanes y se calcula en fen (1/100 de yuan). Rutas como creación, ciudadano, nodo completo, banco de reserva provincial y emisión de resolución se rigen por el acuerdo respectivamente; El sistema, los detalles de emisión y los umbrales de gobernanza se pueden encontrar en el documento técnico [Libro blanco](../../../CitizenChainWhitepaper.md). Otras cadenas nacionales establecen sus propias monedas y sistemas de acuerdo con sus propias reglas nacionales.

Los mecanismos de emisión nativa de cada CitizenChain nacional solo emiten la moneda nativa del país; no ofrecen emisión de tokens definidos por usuarios. Las representaciones de monedas extranjeras y las participaciones LP se mantienen como contabilidad del protocolo. La emisión en cadenas externas y las restricciones a la emisión de tokens mediante contratos se diseñarán por separado.

<a id="start"></a>

## Comience: descargue, sincronice, seleccione negocios

### 1. Instale el paquete de nodo que coincida con su dispositivo

Abra la página de lanzamiento oficial [Página oficial de lanzamiento](https://github.com/crcfrcn/citizenchain/releases) y seleccione el archivo adjunto según el nombre de la plataforma y la arquitectura de la CPU. El paquete de instalación del nodo incluye el programa del nodo, el terminal de escritorio y los componentes de soporte requeridos por OnState.

| Plataforma | arquitectura de CPU | Publicar archivo adjunto |
|---|---|---|
| macOS | Apple Silicon / ARM64 | `citizenchain-macOS-v*.zip` |
| Windows | x86-64 | `citizenchain-Windows-v*.exe` |
| LinuxARM | ARM64 | `citizenchain-LinuxARM-v*.deb` |
| LinuxAMD | x86-64 | `citizenchain-LinuxAMD-v*.deb` |

Ejecute el instalador en el paquete después de la descompresión en macOS; ejecute el instalador en Windows; la instalación de Linux corresponde a `.deb`. El archivo `.wasm` en la versión `WASM` se utiliza para la entrega del tiempo de ejecución en cadena. Para uso diario, seleccione el paquete de instalación del nodo en la tabla anterior.

### 2. Inicie el nodo y espere la sincronización.

Abra CitizenChain y confirme el inicio en la página de inicio de **→ Iniciar nodo**. Verifique el estado de la conexión, la altura del bloque y la altura de confirmación final, y espere la sincronización del nodo.

El logotipo del país en la parte superior refleja la cadena en funcionamiento real; el menú de idioma en la esquina superior derecha se usa para cambiar el idioma de la interfaz. El software, las regulaciones de la cadena y la información de la moneda local de China Chain corresponden a la red CN.

### 3. Seleccione una cuenta y maneje el negocio.

| portal de escritorio | Operaciones principales |
|---|---|
| **Inicio** | Seleccione la billetera de transacciones, vea la dirección y el saldo y envíe transferencias en moneda local en esta cadena |
| **Transacción entre cadenas** | Seleccione la cadena receptora para manejar la transferencia de activos o maneje el mismo intercambio de billetera en la cadena de tenencia actual. |
| Registro de transacciones **** | Verifique el estado de confirmación y los resultados de la ejecución después del envío |
| **minería** | Verifique el estado de minería y la potencia informática del nodo, y configure el método de participación según sea necesario |
| **Comité de Reserva Nacional/Comité de Reserva Provincial/Banco de Reserva Provincial** | El personal autorizado se encarga de los correspondientes servicios de gobierno organizacional. |
| **OnState** | Iniciar y abrir la plataforma institucional de negocios. |
| **Conjunto** | Ver el modo de nodo, la clave, la cuenta de recompensa y la configuración relacionada con la autenticación del dispositivo |
| **Libro Blanco / Constitución Civil** | Lea la filosofía del proyecto y las reglas públicas. |

La cuenta fría puede agregar la dirección en la administración de billetera, y **CitizenWallet (CitizenWallet)** escanea la solicitud de firma, la revisa fuera de línea y devuelve la firma; la entrada de firma activa está autorizada de acuerdo con el proceso de certificación de dispositivos existente. Los métodos de creación, importación y firma de cuentas están sujetos a las funciones admitidas por la billetera utilizada y la etapa de firma en cadena.

**La creación de una billetera y la obtención de la ciudadanía se manejan por separado.** El registro de ciudadanos se completa a través de una oficina de registro autorizada; Las calificaciones de votación también deben cumplir reglas como la validez de la identidad, la vinculación de cuentas, el alcance de la votación y las instantáneas de las propuestas.

### 4. Revisar, firmar y ver el resultado final.

Cuando maneje fondos o negocios de administración, verifique la cadena, la cuenta, el beneficiario, el monto, la tarifa y la acción específica, y luego siga las instrucciones para completar la firma. Después del envío, verifique los resultados en el registro de transacciones o en la página de propuesta; "Enviado" significa que la transacción ha sido enviada y la efectividad real está sujeta a la ejecución en cadena y la confirmación final.

<a id="onstate"></a>

### Personal institucional: Ingrese OnState

En el nodo **OnState → inicie OnState**, haga clic en la entrada de la página para abrir el banco de trabajo en el navegador del sistema. Cuando se conecte por primera vez, siga las indicaciones de la interfaz para completar la configuración de conexión confiable, use su billetera para escanear el código QR para iniciar sesión y luego seleccione la organización y el puesto para el cual tiene un puesto válido.

| módulo | Propósito principal |
|---|---|
| Registro | Se han conectado al negocio registro de ciudadanos, pasaporte electrónico, registro de organizaciones, nombramiento de trabajo y personal, etc. |
| Yuan legislativo | Biblioteca jurídica, propuestas legislativas, votaciones representativas y resultados de etapa. |
| Yuan Judicial | Organización, puesto, personal y banco de trabajo de cuentas, así como accesos comerciales abiertos según permisos. |
| Instituciones privadas | Información, posiciones, cuentas y servicios exclusivos accedidos de esta organización. |

La plataforma abre funciones según la autorización en la cadena. El archivo completo con el nombre real se almacena localmente en el registro, y los asuntos relacionados con cambios en la cadena son firmados por la billetera y verificados por Runtime. Para obtener más información, consulte la descripción [OnState explicación](../../../CitizenChainOnState.md).

## Transferencia entre cadenas e intercambio en la misma billetera

![Cada país mantiene CitizenChain independiente, utilizando CC58 para localizar al par y conectar mediante mensajes y pruebas; Las transferencias y los intercambios se realizan por separado](national-networks.svg)

| | Transferencia entre cadenas | "Intercambio entre cadenas" en la interfaz |
|---|---|---|
| lo que quieres hacer | Transferir un activo a una cuenta receptora en otra cadena | Cambie una moneda que tenga por otra moneda |
| Ejemplo | 100 GMB de cadena china → billetera de pago de cadena de otro país | Utilizo GMB en la cadena actual para intercambiar por activos en USD que han sido aceptados en la cadena. |
| Bienes recibidos | Mantenga la identidad del activo emitido original, 100 GMB siguen siendo GMB | Obtenga diferentes monedas, el monto está determinado por el límite de cotización y firma en el pool |
| Lugar de ejecución | Cadena de inicio, cadena de recepción, a través de la cadena de emisión de activos cuando sea necesario | El fondo común de AMM de la cadena de tenencia actual, devuelto a la misma cuenta de firma |
| Premisa | Protocolos compatibles, registro completo, RPC disponibles, certificados de finalidad y estado | Activos aceptados, fondos comunes, liquidez, saldos y límites de cantidad efectivos |

Después de seleccionar la cadena receptora en la página para transferencia entre cadenas, el nodo prepara automáticamente el registro necesario de acuerdo con el RPC**de la cadena en**CC58. Después de que el usuario completa la firma de una transacción, el nodo continúa entregando el certificado, confirma la llegada y liquida la cuenta; Solo se une a la cadena de emisión cuando se requiere participación en la cadena de emisión. Los usuarios completan la operación a través de la interfaz de consulta y firma existente sin ejecutar programas de retransmisión adicionales.

Para las transferencias que sean rechazadas o no recibidas al vencimiento, el capital será reembolsado de acuerdo con la prueba en cadena verificada por el protocolo; La tarifa de envío cobrada después de la transmisión exitosa se retendrá de acuerdo con las reglas originales. Cuando la red se interrumpe o la cadena de destino detiene la confirmación final, la tarea aún debe esperar datos verificables y el tiempo local no puede reemplazar el certificado de reembolso. Mantenga el nodo en ejecución para continuar con el procesamiento y, después de reiniciar, las tareas firmadas se restaurarán desde el registro persistente local.

Para intercambiar, utilice el fondo de capital y la cotización de la cadena de tenencia actual, y debe confirmar la cantidad mínima recibida o la cantidad máxima gastada. La precisión de la moneda y las tarifas se leen de acuerdo con la cadena y el activo correspondientes, y el tipo de cambio cambia con la reserva.

<a id="deploy"></a>

## Ejecutar un nodo

Conéctese a la cadena nacional existente y utilice el paquete de nodos publicado por esta cadena para tener la misma regulación de cadena congelada **que**. Para crear una nueva cadena nacional, primero complete el proceso de creación y adaptación nacional ](#national) en la siguiente sección de [.

### ejecución de escritorio

Descargue el paquete de instalación e inicie el nodo en la página de inicio para ingresar al proceso de ejecución local; Prepare la conexión RPC TLS local en el escritorio. La sincronización inicial requiere descargar y verificar los datos de la cadena, y el tiempo requerido depende de la escala histórica, la red y las condiciones del disco.

Los ajustes ofrecen dos modos de nodo. La selección se guarda y se aplica la próxima vez que se inicie el nodo.

- **Archivo de nodo completo (canon, predeterminado)**: Conserva todo el historial canónico y elimina las bifurcaciones descartadas.
- **Nodo completo podado (pruned)**: Conserva los datos de los últimos 64 bloques finalizados para reducir el uso de disco.

Los servicios de interoperabilidad que proporcionen pruebas completas del estado histórico deben usar nodos completos de archivo.

### Linux / Ejecutar sin interfaz

Primero instale el `.deb` oficial correspondiente a la arquitectura y prepare la política de cadena congelada y el certificado RPC TLS de la red. La línea de comando RPC requiere la cadena de certificados PEM con la ruta absoluta de **y la clave privada DER PKCS#8**; para la preparación de certificados específicos, consulte la Lista de verificación de implementación de [Lista de verificación de despliegue Capítulo 5](../../../CitizenChainDeployment.md#chapter-5).

A continuación, inicie un nodo de sincronización de archivos y desactive la minería de CPU y GPU. Primero reemplace los tres `/absolute/path/...` con sus propias rutas de archivo absolutas y asegúrese de que el usuario actual pueda escribir en el directorio de datos:

```sh
export CC_BASE="$HOME/.local/share"
export CC_SPEC="/absolute/path/citizenchain-cn.json"
export CITIZENCHAIN_RPC_TLS_CERTIFICATE="/absolute/path/rpc-cert.pem"
export CITIZENCHAIN_RPC_TLS_PRIVATE_KEY="/absolute/path/rpc-key.der"

CITIZENCHAIN_HEADLESS=1 citizenchain \
  --chain "$CC_SPEC" \
  --base-path "$CC_BASE" \
  --name citizenchain-cn-node-1 \
  --mining-threads 0 \
  --no-gpu \
  --state-pruning archive \
  --blocks-pruning archive \
  --rpc-port 9944 \
  --rpc-methods Safe \
  --listen-addr /ip4/0.0.0.0/tcp/30333/wss
```

El directorio de países para este ejemplo es `$CC_BASE/citizenchain-cn/`. `--base-path` apunta al directorio principal del directorio de países y el ID del país está determinado por la regla de la cadena. Cuando se ejecuta en segundo plano durante un tiempo prolongado, los parámetros de inicio verificados, el entorno y el usuario en ejecución se escriben en el servicio del sistema, y ​​el administrador de servicios supervisa la salida y el reinicio.

| interfaz | Ejemplo predeterminado | Propósito |
|---|---|---|
| P2P | `30333`, transmisión WSS | Descubrimiento de nodos, propagación de bloques y transacciones en la red. |
| RPC nativo | `https://127.0.0.1:9944` | Consulta del cliente y envío de transacciones, utilizando la conexión TLS del nodo |
| RPC HTTPS externo | Implementado y registrado por el país. | Proporcionar las capacidades requeridas de consulta, lectura de pruebas y envío de transacciones a cadenas compatibles. |
| OnState | Mostrado por la página de la plataforma. | Portal empresarial institucional en navegador. |

P2P y RPC tienen cada uno sus usos. El backend de cadena cruzada ubica el RPC del par de acuerdo con CC58, que se verifica mediante verificación de tiempo de ejecución en ambos extremos; el alcance del método, el certificado y la política de acceso del RPC público se configuran de acuerdo con el documento de implementación.

Verificar después del inicio**Hash de génesis real, PeerId, estado de sincronización y altura de confirmación final**. Participar en PoW puede ajustar el hilo de minería, la cuenta de recompensa y la configuración de GPU compatible según sea necesario; El nodo institucional responsable de la votación final de GRANDPA también debe importar su clave autorizada y completar el servicio en cadena y la configuración de autoridad. Los nodos ordinarios conectados a la red no obtienen automáticamente calificaciones de voto institucional.

<a id="national"></a>

## Crea tu propio país CitizenChain

Los equipos técnicos de cada país bifurcan, desarrollan, crean y lanzan paquetes de instalación de forma independiente. Compartir protocolos de interoperabilidad compatibles manteniendo la creación, las cuentas, los libros mayores y los sistemas independientes del país.

1. **determina el sistema nacional.** Establecer áreas administrativas, tipos de organizaciones, cargos, cargos, autoridades, umbrales de votación, emisión, destrucción y tarifas, y preparar el libro blanco, la constitución y el contenido de la plataforma de organización del país.
2. **Seleccione la identidad nacional y adapte el código.** Seleccione la información de registro CC58 por código de país; Complete la adaptación nacional de las reglas comerciales, el directorio de organizaciones, la plataforma y las pruebas en su propio Fork.
3. **genera y congela la creación.** prepara la cuenta inicial, la autoridad, la clave pública y el saldo del país, genera las reglas de la cadena del país, verifica el hash de creación y la raíz del estado y distribuye el mismo `chains/citizenchain-xx.json` a todos los nodos.
4. Nodo de implementación y plataforma de organización **.** utiliza directorios de datos independientes, identidades de red, puertos y certificados para completar la sincronización, finalidad, firma y aceptación de la autoridad institucional.
5. Interoperabilidad de registro y aceptación **.** Registre completamente la cadena nacional y RPC en CC58, confirme que el tiempo de ejecución que realmente se ejecuta en cada cadena interoperable incluya registro y protocolos compatibles, y verifique las transferencias entre cadenas, los reembolsos al vencimiento y el reenvío necesario de la cadena de emisión.
6. **se publica y mantiene de forma independiente.** guarda el código fuente correspondiente, el paquete de nodos, el tiempo de ejecución, la especificación de la cadena y el registro de aceptación, y maneja las actualizaciones posteriores de acuerdo con las reglas de gobernanza nacional.

El código de país es responsable de seleccionar el estado del registro; Las regiones administrativas, las instituciones, las autoridades y los sistemas monetarios todavía están determinados por la implementación nacional. Las actualizaciones de CC58 entran en vigor con la entrega del software y el tiempo de ejecución correspondientes; El acceso a las cadenas existentes requiere la finalización del acuerdo y prueba de aceptación. El registro en cadena es un acceso técnico y la identidad oficial y los derechos civiles del país se confirman según el sistema nacional.

Para conocer la ruta de modificación completa, la generación de creación, el comando de implementación y los pasos de aceptación, consulte la lista de implementación [CitizenChain lista de despliegue](../../../CitizenChainDeployment.md). La CLI reservada `crosschain-relay` se puede utilizar para operación, mantenimiento y diagnóstico independientes; La ruta de procesamiento automático de las transferencias de escritorio actuales se muestra arriba.

<a id="architecture"></a>

## Arquitectura técnica y división del trabajo del código fuente.

### Los cuatro componentes principales de este repositorio

| Directorio | Asunto | Responsabilidades y principales tecnologías. |
|---|---|---|
| [`node/`](../../../node/) | Programa de nodo Nodo | Óxido, libp2p, RocksDB; Generación de bloques PoW, cableado de finalidad GRANDPA, protección de constitución y protección de nodos; Tauri / Reaccionar escritorio |
| [`runtime/`](../../../runtime/) | Tiempo de ejecución Runtime | Basado en Polkadot SDK/FRAME, utilizando WASM para implementar reglas de identidad, cuenta, activos, emisión, institución, votación, legislación y gobernanza. |
| [`onstate/`](../../../onstate/) | OnState En China | Óxido/Axum, PostgreSQL, Reaccionar; banco de trabajo organizativo modular, inicio de sesión, gestión empresarial y gestión de datos locales |
| [`onapp/`](../../../onapp/) | Aplicaciones en cadena OnApp | Host común, aplicación personal, espacio de trabajo para instituciones privadas y módulos empresariales de Tuyu |

PoW es responsable de generar bloques y GRANDPA es responsable de la confirmación final. Las transacciones de cuentas nativas adoptan reglas de firma de acuerdo con la etapa en cadena: sr25519 y ML-DSA-65 se admiten en la etapa de génesis, y ML-DSA-65 se usa en el tiempo de ejecución; las billeteras y los nodos deben coincidir con las reglas de etapa de la cadena de destino.

El proyecto también está conectado a transacciones compatibles con Ethereum y RPC. Las billeteras, herramientas de contrato y métodos de llamada relevantes deben verificar las capacidades admitidas por el tiempo de ejecución actual.

### Continuar posicionando y logrando

```text
citizenchain/
├── node/
│   ├── exchange/               # Transferencias entre cadenas, intercambios y consulta de resultados de ejecución
│   │   ├── transfer/           # Mensajes dirigidos, comprobante de entrega, facturación y reembolsos
│   │   └── exchange/           # Mismo intercambio de billetera y cotización de la cadena actual.
│   ├── frontend/               # Interfaz de escritorio de nodo
│   ├── guard/                  # Constitución y cadena de guardias estatales.
│   └── src/                    # Alojamiento de nodos, RPC, inicio y ciclo de vida
├── runtime/
│   ├── genesis/             # Tipo de intercambio, datos del país, identidad, tarifas y otras reglas
│   ├── trade/crosschain/ # Protocolo de transferencia y adaptación delgada de AMM ascendente
│   ├── vote/           # Motor de votación compartido
│   ├── entity/                 # Instituciones públicas y privadas
│   ├── governance/             # Actualizar, destruir y verificar la gestión de claves
│   └── issuance/               # Varios módulos de distribución.
├── onstate/                    # Host de plataforma y módulo de negocio institucional
├── onapp/                      # Host de aplicaciones, aplicación personal, instituciones privadas y módulos de Tuyu
├── assets/                     # readme/ ilustraciones e icons/ iconos del producto
├── chains/                     # Documentos de normativa de cadena de cada país.
├── crates/                     # Componentes compartidos en este almacén.
└── scripts/                    # Construcción, entrega en tiempo de ejecución y ensamblaje de recursos de plataforma de organización
```

### productos de soporte

| Productos | Posicionamiento |
|---|---|
| [CiudadanoApp · Ciudadano](https://github.com/crcfrcn/citizenapp) | Nodos ligeros en red iOS/Android, billeteras activas, interacción de identidad y votación |
| [Billetera Ciudadana · CitizenWallet](https://github.com/crcfrcn/citizenwallet) | Gestión, revisión y firma de cuentas fuera de línea de iOS/Android |
| [CitizenSDK · Paquete de software ciudadano](https://github.com/crcfrcn/citizensdk) | Cuentas compartidas, direcciones, firmas, clientes ligeros y capacidades de escaneo de códigos QR |
| [Servicio Ciudadano · CitizenServe](https://github.com/crcfrcn/citizenserve) | Servicio independiente off-chain para terminales móviles |
| [CC58](../../../cc58/) | Nombre de la cadena nacional, prefijo de dirección, moneda, precisión, identidad de creación, RPC y otra información de registro |

### Construir desde la fuente

Primero seleccione el código fuente para enviar y conservar el archivo de bloqueo. La versión de la herramienta y la matriz de la plataforma se basan en [`scripts/config.mjs`](../../../scripts/config.mjs). Para conocer las dependencias nativas y los pasos de compilación formales, consulte [GitHub Actions](../../../.github/workflows/). La declaración actual utiliza Rust `1.97.1`, Node.js `25.2.1`, Protobuf `35.0` y PostgreSQL `19.0`; Las compilaciones de escritorio también requieren el compilador de la plataforma correspondiente, dependencias nativas de Tauri y herramientas de empaquetado.

La entrada de compilación es:

```sh
node scripts/build.mjs macos
node scripts/build.mjs windows
node scripts/build.mjs linux-arm
node scripts/build.mjs linux-amd
```

**Seleccione un comando a la vez que coincida con su host de compilación y arquitectura de CPU.** Estas son las entradas de compilación después de configurar las dependencias. Las compilaciones dedicadas no nativas deben preparar el directorio de distribución de PostgreSQL `CITIZENCHAIN_PG_DIST`, la ruta del protocolo y otros entornos de acuerdo con el flujo de trabajo correspondiente; La firma formal, la certificación notarial y la autorización de macOS en cada plataforma utilizan la configuración del flujo de trabajo. El producto se encuentra en `target/build/<平台>/artifact/`.

El paquete de instalación completo consta de scripts para ensamblar nodos, interfaces, módulos de OnState y recursos en ejecución. Para comandos específicos para desarrollo y pruebas, puede continuar viendo [Descripción del nodo](../../../CitizenChainNode.md), [Descripción en tiempo de ejecución](../../../CitizenChainRuntime.md) y el flujo de trabajo correspondiente.

<a id="docs"></a>

## Navegación de documentos

| Documentación | Leer contenido |
|---|---|
| [CitizenChain documento técnico](../../../CitizenChainWhitepaper.md) | Concepto de proyecto, diseño de cadena soberana, emisión de moneda, identidad, gobernanza y productos de apoyo. |
| [CitizenChain lista de despliegue](../../../CitizenChainDeployment.md) | Adaptación, creación, nodo, RPC, interoperabilidad y aceptación de National Fork |
| Descripción del nodo [Descripción del nodo](../../../CitizenChainNode.md) | Nodos, billeteras, minería, instituciones y funciones de escritorio. |
| [Descripción en tiempo de ejecución](../../../CitizenChainRuntime.md) | Identidad en cadena, activos, instituciones, votación y reglas públicas. |
| [OnState explicación](../../../CitizenChainOnState.md) | Banco de trabajo de organización, inicio de sesión, posición y procesamiento comercial. |

## Participar en el desarrollo y la concesión de licencias.

Los problemas se pueden informar a través de [Issues](https://github.com/crcfrcn/citizenchain/issues) y las mejoras se pueden enviar mediante Pull Request. Los cambios que involucran cuentas, permisos, votación, creación, moneda o protocolos entre cadenas deben sincronizarse con los documentos y la aceptación correspondientes, y se debe aclarar su alcance de compatibilidad.

El código independiente de **en este almacén adopta MIT**. Los componentes upstream, las modificaciones derivadas y las distribuciones combinadas conservan sus respectivos términos aplicables; consulte [LICENSE](../../../LICENSE), [Apache-2.0](../../../LICENSE-APACHE-2.0) y [GPL-3.0](../../../LICENSE-GPL-3.0). Gracias a Polkadot SDK y varios proyectos de código abierto ascendentes.

---

Esta traducción es una traducción automática; los comandos, rutas y nombres de interfaces siguen siendo los mismos y el significado técnico está sujeto al texto original en chino simplificado. [简体中文](../../../README.md)
