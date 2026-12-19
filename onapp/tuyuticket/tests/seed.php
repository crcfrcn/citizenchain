<?php
// 在隔离业务库内使用原版实体和业务处理器创建一场活动和一张已付款的样票。
declare(strict_types=1);

use HiEvents\DomainObjects\Enums\EventCategory;
use HiEvents\DomainObjects\Enums\ProductPriceType;
use HiEvents\DomainObjects\Enums\ProductType;
use HiEvents\DomainObjects\Status\EventStatus;
use HiEvents\Helper\IdHelper;
use HiEvents\Models\Account;
use HiEvents\Models\AccountUser;
use HiEvents\Models\Attendee;
use HiEvents\Models\Order;
use HiEvents\Models\ProductCategory;
use HiEvents\Models\ProductPrice;
use HiEvents\Models\User;
use HiEvents\Services\Application\Handlers\Event\CreateEventHandler;
use HiEvents\Services\Application\Handlers\Event\DTO\CreateEventDTO;
use HiEvents\Services\Application\Handlers\Organizer\CreateOrganizerHandler;
use HiEvents\Services\Application\Handlers\Organizer\DTO\CreateOrganizerDTO;
use HiEvents\Services\Application\Handlers\Product\CreateProductHandler;
use HiEvents\Services\Application\Handlers\Product\DTO\UpsertProductDTO;
use HiEvents\Services\Domain\Product\DTO\ProductPriceDTO;
use Illuminate\Contracts\Console\Kernel;
use Illuminate\Support\Facades\Auth;
use Illuminate\Support\Facades\DB;

require getcwd() . '/vendor/autoload.php';
$app = require getcwd() . '/bootstrap/app.php';
$app->make(Kernel::class)->bootstrap();
$fixture = json_decode(stream_get_contents(STDIN), true, flags: JSON_THROW_ON_ERROR);
DB::transaction(function () use ($fixture) {
    $account = Account::query()->where('short_id', 'tuyu-local')->firstOrFail();
    $employee = User::query()->create([
        'email' => $fixture['employee'], 'password' => password_hash($fixture['password'], PASSWORD_BCRYPT),
        'first_name' => 'Onapp', 'last_name' => 'Employee', 'timezone' => 'UTC', 'locale' => 'en',
        'email_verified_at' => now(),
    ]);
    AccountUser::query()->create([
        'account_id' => $account->id, 'user_id' => $employee->id, 'role' => 'ADMIN',
        'status' => 'ACTIVE', 'is_account_owner' => false,
    ]);
    User::setCurrentAccountId((int)$account->id);
    Auth::login($employee);
    $organizer = app(CreateOrganizerHandler::class)->handle(new CreateOrganizerDTO(
        name: 'Onapp Organizer', email: 'organizer@example.invalid',
        account_id: $account->id, timezone: 'UTC', currency: 'CNY',
    ));
    $event = app(CreateEventHandler::class)->handle(new CreateEventDTO(
        title: $fixture['event'], organizer_id: $organizer->getId(), account_id: $account->id,
        user_id: $employee->id, start_date: now()->addHours(4)->toDateTimeString(),
        end_date: now()->addHours(8)->toDateTimeString(), description: 'Onapp fixture',
        timezone: 'UTC', currency: 'CNY', category: EventCategory::OTHER, status: EventStatus::LIVE->name,
    ));
    $category = ProductCategory::query()->where('event_id', $event->getId())->firstOrFail();
    $product = app(CreateProductHandler::class)->handle(new UpsertProductDTO(
        account_id: $account->id, event_id: $event->getId(), product_category_id: $category->id,
        title: 'Admission', type: ProductPriceType::FREE, product_type: ProductType::TICKET,
        prices: collect([new ProductPriceDTO(price: 0.0, label: 'General Admission', initial_quantity_available: 20)]),
        max_per_order: 4, min_per_order: 1, description: 'Onapp fixture ticket',
    ));
    $price = ProductPrice::query()->where('product_id', $product->getId())->firstOrFail();
    $order = Order::query()->create([
        'short_id' => IdHelper::shortId(IdHelper::ORDER_PREFIX), 'public_id' => 'order_onapp_fixture',
        'event_id' => $event->getId(), 'currency' => 'CNY', 'status' => 'COMPLETED',
        'payment_status' => 'PAYMENT_RECEIVED', 'email' => 'visitor@example.invalid',
    ]);
    $attendee = Attendee::query()->create([
        'short_id' => 'fixture-ticket', 'public_id' => 'ticket_onapp_fixture',
        'first_name' => 'Onapp', 'last_name' => 'Visitor', 'email' => 'visitor@example.invalid',
        'status' => 'ACTIVE', 'locale' => 'en', 'order_id' => $order->id,
        'event_id' => $event->getId(), 'product_id' => $product->getId(), 'product_price_id' => $price->id,
    ]);
    echo json_encode(['event' => $event->getId(), 'product' => $product->getId(), 'attendee' => $attendee->public_id], JSON_THROW_ON_ERROR);
});
