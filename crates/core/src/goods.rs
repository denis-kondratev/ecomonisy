//! Товары и склады. Количество меняется только через методы `Goods`, как деньги через `Ledger`.

use std::fmt;

use serde::{Deserialize, Serialize};

/// Количество товара в тысячных долях единицы.
pub type Qty = i64;

/// Тысячных долей в одной единице товара.
pub const UNIT: Qty = 1000;

/// Товар и одновременно профессия того, кто его делает.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Good {
    Food,
    Clothes,
    Tools,
    /// Развлечения: билет на выступление артиста.
    Shows,
    Phones,
    /// Работа строителя. Вложенная в дом, она и есть его размер.
    Housing,
    Furniture,
    /// Время врача.
    Medicine,
    /// Время учителя. Единица – урок одному ученику.
    Lessons,
    /// Торговля. Своего товара и цены у неё нет, «выпуск» – сколько груза помещается в повозку.
    Trade,
}

impl Good {
    pub const COUNT: usize = 10;
    /// Новые товары – только в конец: по этому порядку боты получают таланты.
    pub const ALL: [Self; Self::COUNT] = [
        Self::Food,
        Self::Clothes,
        Self::Tools,
        Self::Shows,
        Self::Phones,
        Self::Housing,
        Self::Furniture,
        Self::Medicine,
        Self::Lessons,
        Self::Trade,
    ];

    /// Имя в настройках и CSV.
    pub fn key(self) -> &'static str {
        match self {
            Self::Food => "food",
            Self::Clothes => "clothes",
            Self::Tools => "tools",
            Self::Shows => "shows",
            Self::Phones => "phones",
            Self::Housing => "housing",
            Self::Furniture => "furniture",
            Self::Medicine => "medicine",
            Self::Lessons => "lessons",
            Self::Trade => "trade",
        }
    }

    /// Бывает ли вещь простой и дорогой. У еды и инструментов качества нет, а дом лучше тот, который больше.
    pub fn has_quality(self) -> bool {
        matches!(self, Self::Clothes | Self::Shows | Self::Phones | Self::Furniture)
    }

    /// Вещи, которых держат много сразу: каждая следующая нужна меньше, а надоевшие меняют на лучшие.
    pub(crate) fn is_collected(self) -> bool {
        matches!(self, Self::Clothes | Self::Furniture)
    }

    /// Услуга – это время продавца: впрок её не сделать, а непроданное к вечеру пропадает.
    pub fn is_service(self) -> bool {
        self == Self::Shows || self.is_hired()
    }

    /// Мастера нанимают на любую часть дня. Утром ещё не известно, сколько он сегодня проработает.
    pub fn is_hired(self) -> bool {
        matches!(self, Self::Housing | Self::Medicine | Self::Lessons)
    }

    /// Товар, который можно отвезти в другое село. Его выпуск зависит и от земли.
    pub fn is_carried(self) -> bool {
        matches!(self, Self::Food | Self::Clothes | Self::Tools | Self::Phones | Self::Furniture)
    }

    /// Помогают ли в этом деле инструменты и машины. Артисту – нет.
    pub(crate) fn uses_tools(self) -> bool {
        self != Self::Shows
    }
}

/// Переводит единицы из настроек в тысячные доли.
pub fn to_qty(units: f64) -> Qty {
    (units * UNIT as f64).round() as Qty
}

pub fn to_units(qty: Qty) -> f64 {
    qty as f64 / UNIT as f64
}

/// То же для сумм по многим ботам и дням, которые могут не поместиться в `Qty`.
pub(crate) fn total_units(qty: i128) -> f64 {
    qty as f64 / UNIT as f64
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GoodsError {
    NegativeQuantity {
        good: Good,
        qty: Qty,
    },
    Shortage {
        good: Good,
        bot: usize,
        available: Qty,
        qty: Qty,
    },
    /// Количество не помещается в счётчик.
    Overflow(Good),
    Imbalance {
        good: Good,
        stored: Qty,
        expected: Qty,
        flows: Flows,
    },
}

impl fmt::Display for GoodsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NegativeQuantity { good, qty } => {
                write!(f, "отрицательное количество товара {}: {qty}", good.key())
            }
            Self::Shortage { good, bot, available, qty } => {
                write!(f, "у бота {bot} есть {available} товара {}, нужно {qty}", good.key())
            }
            Self::Overflow(good) => write!(f, "слишком много товара {}", good.key()),
            Self::Imbalance { good, stored, expected, flows } => write!(
                f,
                "товар {} не сходится: на складах {stored}, должно быть {expected}, за день {flows:?}",
                good.key()
            ),
        }
    }
}

impl std::error::Error for GoodsError {}

/// Движение одного товара за день.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Flows {
    /// Остаток по итогам прошлой сверки.
    pub opening: Qty,
    pub produced: Qty,
    /// Добыто натуральным хозяйством, в выпуск не входит.
    pub foraged: Qty,
    pub consumed: Qty,
    pub worn: Qty,
    /// Пропало непроданным: пустые места в зале, время строителя без заказа, недоделанный телефон ушедшего
    /// мастера, остатки, которые уже не стоит продавать.
    pub lost: Qty,
    /// Выброшено ещё целым: сменили на лучшее.
    pub discarded: Qty,
}

impl Flows {
    fn closing(&self) -> Qty {
        self.opening + self.produced + self.foraged - self.consumed - self.worn - self.lost - self.discarded
    }
}

/// Запасы одного товара у всех ботов.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct Store {
    /// Личные вещи: запас еды, гардероб, рабочие инструменты, дом, мебель. Их не продают.
    own: Vec<Qty>,
    /// Товар на продажу.
    shop: Vec<Qty>,
    /// Среднее качество личных вещей и товара на продажу. Пока вещей нет – качество последних.
    own_quality: Vec<f64>,
    shop_quality: Vec<f64>,
    flows: Flows,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Goods {
    stores: [Store; Good::COUNT],
    /// Инструменты, вложенные в машины, в том числе в недостроенную. Это тоже запас: они сходятся при сверке.
    installed: Vec<Qty>,
    /// Свои инструменты работника, отложенные на время работы в фирме: в `own` и `installed` тогда лежат инструменты
    /// и машины его рабочего места, а они принадлежат фирме.
    stashed: Vec<Qty>,
    /// Свободные рабочие места на складе фирмы каждого владельца.
    depot: Vec<Vec<Place>>,
}

/// Рабочее место, на котором сейчас никто не работает.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Place {
    pub tools: Qty,
    /// Инструменты в машинах, в том числе в недостроенной.
    pub installed: Qty,
}

impl Goods {
    /// Раздаёт всем ботам одинаковый стартовый запас личных вещей.
    pub fn new(population: usize, initial: [Qty; Good::COUNT]) -> Self {
        let stores = initial.map(|qty| Store {
            own: vec![qty; population],
            shop: vec![0; population],
            own_quality: vec![1.0; population],
            shop_quality: vec![1.0; population],
            flows: Flows { opening: qty * population as Qty, ..Flows::default() },
        });
        Self {
            stores,
            installed: vec![0; population],
            stashed: vec![0; population],
            depot: vec![Vec::new(); population],
        }
    }

    pub fn own(&self, good: Good, bot: usize) -> Qty {
        self.stores[good as usize].own[bot]
    }

    pub fn shop(&self, good: Good, bot: usize) -> Qty {
        self.stores[good as usize].shop[bot]
    }

    /// Товар на продажу у всех ботов.
    pub(crate) fn shops(&self, good: Good) -> &[Qty] {
        &self.stores[good as usize].shop
    }

    /// Среднее качество товара на продажу у всех ботов.
    pub(crate) fn shop_qualities(&self, good: Good) -> &[f64] {
        &self.stores[good as usize].shop_quality
    }

    /// Среднее качество личных вещей бота.
    pub fn own_quality(&self, good: Good, bot: usize) -> f64 {
        self.stores[good as usize].own_quality[bot]
    }

    /// Среднее качество товара на продажу.
    pub fn shop_quality(&self, good: Good, bot: usize) -> f64 {
        self.stores[good as usize].shop_quality[bot]
    }

    pub fn flows(&self, good: Good) -> &Flows {
        &self.stores[good as usize].flows
    }

    /// Открывает новый день. Остаток берётся из прошлого баланса, а не из складов:
    /// так сверка поймает и изменения между днями.
    pub fn start_day(&mut self) {
        for store in &mut self.stores {
            store.flows = Flows { opening: store.flows.closing(), ..Flows::default() };
        }
    }

    /// Выпуск простых вещей.
    pub fn produce(&mut self, good: Good, bot: usize, qty: Qty) -> Result<(), GoodsError> {
        self.produce_quality(good, bot, qty, 1.0)
    }

    /// Выпуск поступает на продажу и смешивается с тем, что уже лежит: качество усредняется.
    pub fn produce_quality(
        &mut self,
        good: Good,
        bot: usize,
        qty: Qty,
        quality: f64,
    ) -> Result<(), GoodsError> {
        self.check_supply(good, qty)?;
        let store = &mut self.stores[good as usize];
        store.shop_quality[bot] = mixed(store.shop[bot], store.shop_quality[bot], qty, quality);
        store.shop[bot] += qty;
        store.flows.produced += qty;
        Ok(())
    }

    /// Натуральное хозяйство: товар сразу становится личным, поэтому продать его нельзя.
    pub fn forage(&mut self, good: Good, bot: usize, qty: Qty) -> Result<(), GoodsError> {
        self.check_supply(good, qty)?;
        let store = &mut self.stores[good as usize];
        store.own[bot] += qty;
        store.flows.foraged += qty;
        Ok(())
    }

    /// Передаёт товар с продажи в личные вещи покупателя. Производитель может взять и у себя.
    pub fn hand_over(&mut self, good: Good, from: usize, to: usize, qty: Qty) -> Result<(), GoodsError> {
        let store = &mut self.stores[good as usize];
        withdraw(&mut store.shop, good, from, qty)?;
        let quality = store.shop_quality[from];
        store.own_quality[to] = mixed(store.own[to], store.own_quality[to], qty, quality);
        store.own[to] += qty;
        Ok(())
    }

    /// Передаёт товар с одной полки на другую: купили, чтобы перепродать.
    pub fn pass_on(&mut self, good: Good, from: usize, to: usize, qty: Qty) -> Result<(), GoodsError> {
        let store = &mut self.stores[good as usize];
        withdraw(&mut store.shop, good, from, qty)?;
        store.shop_quality[to] = mixed(store.shop[to], store.shop_quality[to], qty, store.shop_quality[from]);
        store.shop[to] += qty;
        Ok(())
    }

    pub fn consume(&mut self, good: Good, bot: usize, qty: Qty) -> Result<(), GoodsError> {
        let store = &mut self.stores[good as usize];
        withdraw(&mut store.own, good, bot, qty)?;
        store.flows.consumed += qty;
        Ok(())
    }

    pub fn wear(&mut self, good: Good, bot: usize, qty: Qty) -> Result<(), GoodsError> {
        let store = &mut self.stores[good as usize];
        withdraw(&mut store.own, good, bot, qty)?;
        store.flows.worn += qty;
        Ok(())
    }

    /// Целая вещь больше не нужна.
    pub fn discard(&mut self, good: Good, bot: usize, qty: Qty) -> Result<(), GoodsError> {
        let store = &mut self.stores[good as usize];
        withdraw(&mut store.own, good, bot, qty)?;
        store.flows.discarded += qty;
        Ok(())
    }

    pub fn installed(&self, bot: usize) -> Qty {
        self.installed[bot]
    }

    /// Рабочие инструменты становятся частью машины.
    pub fn install(&mut self, bot: usize, qty: Qty) -> Result<(), GoodsError> {
        withdraw(&mut self.stores[Good::Tools as usize].own, Good::Tools, bot, qty)?;
        self.installed[bot] += qty;
        Ok(())
    }

    /// Разбирает машины бота: `returned` инструментов снова рабочие, остальное – лом.
    pub fn dismantle(&mut self, bot: usize, returned: Qty) -> Result<(), GoodsError> {
        withdraw(&mut self.installed, Good::Tools, bot, returned)?;
        let store = &mut self.stores[Good::Tools as usize];
        store.own[bot] += returned;
        store.flows.worn += std::mem::take(&mut self.installed[bot]);
        Ok(())
    }

    pub fn stashed(&self, bot: usize) -> Qty {
        self.stashed[bot]
    }

    pub fn depot(&self, owner: usize) -> &[Place] {
        &self.depot[owner]
    }

    /// Лучшее из свободных мест: его займёт следующий работник.
    pub(crate) fn best_place(&self, owner: usize) -> Option<Place> {
        self.depot[owner].iter().copied().max_by_key(|place| (place.installed, place.tools))
    }

    /// Бот нанялся: свои инструменты откладывает и занимает лучшее из свободных мест фирмы, а если их нет –
    /// пустое. Машин у него уже нет: он их разобрал.
    pub(crate) fn take_place(&mut self, worker: usize, owner: usize) {
        let own = &mut self.stores[Good::Tools as usize].own[worker];
        self.stashed[worker] += std::mem::take(own);
        let depot = &mut self.depot[owner];
        let best = (0..depot.len()).max_by_key(|&place| (depot[place].installed, depot[place].tools));
        let place = best.map(|place| depot.remove(place)).unwrap_or_default();
        *own += place.tools;
        self.installed[worker] += place.installed;
    }

    /// Работник ушёл: место возвращается на склад фирмы, а его инструменты – к нему.
    pub(crate) fn return_place(&mut self, worker: usize, owner: usize) {
        let own = &mut self.stores[Good::Tools as usize].own[worker];
        let place = Place {
            tools: std::mem::replace(own, std::mem::take(&mut self.stashed[worker])),
            installed: std::mem::take(&mut self.installed[worker]),
        };
        if place != Place::default() {
            self.depot[owner].push(place);
        }
    }

    /// Фирма закрылась: последнее место со склада идёт на продажу. Из машин остаётся `returned`, остальное – лом.
    pub(crate) fn sell_place(&mut self, owner: usize, returned: Qty) -> Result<Qty, GoodsError> {
        let place = self.depot[owner].pop().unwrap_or_default();
        check_qty(Good::Tools, returned)?;
        check_qty(Good::Tools, place.installed - returned)?;
        let store = &mut self.stores[Good::Tools as usize];
        store.shop[owner] += place.tools + returned;
        store.flows.worn += place.installed - returned;
        Ok(place.tools + returned)
    }

    /// Владелец отдаёт купленные инструменты на место работника.
    pub(crate) fn equip(&mut self, owner: usize, worker: usize, qty: Qty) -> Result<(), GoodsError> {
        let own = &mut self.stores[Good::Tools as usize].own;
        withdraw(own, Good::Tools, owner, qty)?;
        own[worker] += qty;
        Ok(())
    }

    /// Непроданное пропадает.
    pub fn lose(&mut self, good: Good, bot: usize, qty: Qty) -> Result<(), GoodsError> {
        let store = &mut self.stores[good as usize];
        withdraw(&mut store.shop, good, bot, qty)?;
        store.flows.lost += qty;
        Ok(())
    }

    /// Новый товар не должен переполнить общую сумму за день, тогда поместятся и запасы каждого бота.
    fn check_supply(&self, good: Good, qty: Qty) -> Result<(), GoodsError> {
        check_qty(good, qty)?;
        let flows = self.flows(good);
        let supply = flows.opening + flows.produced + flows.foraged;
        supply.checked_add(qty).map(|_| ()).ok_or(GoodsError::Overflow(good))
    }

    /// Сверка: было + произведено + добыто - потрачено - износилось - пропало - выброшено = стало.
    pub fn verify(&self) -> Result<(), GoodsError> {
        for good in Good::ALL {
            let store = &self.stores[good as usize];
            let mut stored = store.own.iter().chain(&store.shop).sum::<Qty>();
            if good == Good::Tools {
                stored += self.installed.iter().chain(&self.stashed).sum::<Qty>();
                stored += self.depot.iter().flatten().map(|place| place.tools + place.installed).sum::<Qty>();
            }
            let expected = store.flows.closing();
            if stored != expected {
                return Err(GoodsError::Imbalance { good, stored, expected, flows: store.flows.clone() });
            }
        }
        Ok(())
    }
}

/// Среднее качество после того, как к `old` вещам добавили `new`.
fn mixed(old: Qty, old_quality: f64, new: Qty, new_quality: f64) -> f64 {
    if new == 0 {
        return old_quality;
    }
    let (old, new) = (old as f64, new as f64);
    (old * old_quality + new * new_quality) / (old + new)
}

fn check_qty(good: Good, qty: Qty) -> Result<(), GoodsError> {
    if qty < 0 { Err(GoodsError::NegativeQuantity { good, qty }) } else { Ok(()) }
}

fn withdraw(stocks: &mut [Qty], good: Good, bot: usize, qty: Qty) -> Result<(), GoodsError> {
    check_qty(good, qty)?;
    let available = stocks[bot];
    if available < qty {
        return Err(GoodsError::Shortage { good, bot, available, qty });
    }
    stocks[bot] = available - qty;
    Ok(())
}

/// Количества еды, одежды и инструментов, новинок нет.
#[cfg(test)]
pub(crate) fn basics(food: Qty, clothes: Qty, tools: Qty) -> [Qty; Good::COUNT] {
    let mut all = [0; Good::COUNT];
    all[..3].copy_from_slice(&[food, clothes, tools]);
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    fn two_bots() -> Goods {
        Goods::new(2, basics(5 * UNIT, 2 * UNIT, UNIT))
    }

    #[test]
    fn all_movements_balance() {
        let mut goods = two_bots();
        goods.verify().unwrap();
        goods.start_day();
        goods.produce(Good::Food, 0, 3000).unwrap();
        goods.hand_over(Good::Food, 0, 1, 1200).unwrap();
        goods.consume(Good::Food, 1, 1000).unwrap();
        goods.forage(Good::Food, 0, 400).unwrap();
        goods.wear(Good::Tools, 0, 7).unwrap();
        goods.produce(Good::Shows, 1, 20 * UNIT).unwrap();
        goods.hand_over(Good::Shows, 1, 0, UNIT).unwrap();
        goods.consume(Good::Shows, 0, UNIT).unwrap();
        goods.lose(Good::Shows, 1, 19 * UNIT).unwrap();
        goods.verify().unwrap();
        assert_eq!(goods.shop(Good::Shows, 1), 0);
        assert_eq!(goods.shop(Good::Food, 0), 1800);
        assert_eq!(goods.own(Good::Food, 1), 5200);

        goods.start_day();
        goods.verify().unwrap();
        assert_eq!(goods.flows(Good::Food).opening, 12_400);
        assert_eq!(goods.flows(Good::Food).produced, 0);
    }

    /// Качество следует за вещью: на складе и в гардеробе хранится среднее, покупка его не создаёт и не теряет.
    #[test]
    fn quality_follows_the_goods() {
        let mut goods = two_bots();
        goods.produce_quality(Good::Clothes, 0, 3 * UNIT, 2.0).unwrap();
        goods.produce_quality(Good::Clothes, 0, UNIT, 6.0).unwrap();
        assert_eq!(goods.shop_quality(Good::Clothes, 0), 3.0);
        // В гардеробе уже две простые вещи.
        goods.hand_over(Good::Clothes, 0, 1, 2 * UNIT).unwrap();
        assert_eq!((goods.shop_quality(Good::Clothes, 0), goods.own_quality(Good::Clothes, 1)), (3.0, 2.0));
        goods.discard(Good::Clothes, 1, 4 * UNIT).unwrap();
        goods.hand_over(Good::Clothes, 0, 1, UNIT).unwrap();
        assert_eq!(goods.own_quality(Good::Clothes, 1), 3.0, "от выброшенного ничего не осталось");
        assert_eq!(goods.flows(Good::Clothes).discarded, 4 * UNIT);
        goods.verify().unwrap();
    }

    #[test]
    fn foraged_food_cannot_be_sold() {
        let mut goods = Goods::new(2, [0; Good::COUNT]);
        goods.forage(Good::Food, 0, 400).unwrap();
        assert!(matches!(goods.hand_over(Good::Food, 0, 1, 1), Err(GoodsError::Shortage { .. })));
    }

    #[test]
    fn failed_operations_change_nothing() {
        let mut goods = two_bots();
        assert!(matches!(goods.produce(Good::Food, 0, -1), Err(GoodsError::NegativeQuantity { .. })));
        assert!(matches!(goods.hand_over(Good::Food, 0, 1, 1), Err(GoodsError::Shortage { .. })));
        assert!(matches!(goods.consume(Good::Food, 0, 5001), Err(GoodsError::Shortage { .. })));
        assert!(matches!(goods.wear(Good::Tools, 0, -5), Err(GoodsError::NegativeQuantity { .. })));
        goods.verify().unwrap();
        assert_eq!(goods.own(Good::Food, 0), 5000);
    }

    /// Складываются запасы всех ботов, поэтому переполниться может и общая сумма.
    #[test]
    fn overflow_is_an_error() {
        let mut goods = two_bots();
        goods.produce(Good::Food, 0, Qty::MAX / 2).unwrap();
        assert_eq!(goods.produce(Good::Food, 1, Qty::MAX / 2 + 1), Err(GoodsError::Overflow(Good::Food)));
        assert_eq!(goods.forage(Good::Food, 0, Qty::MAX), Err(GoodsError::Overflow(Good::Food)));
        goods.verify().unwrap();
    }

    #[test]
    fn verify_catches_changes_between_days() {
        let mut goods = two_bots();
        goods.stores[Good::Clothes as usize].own[1] += 1;
        goods.start_day();
        assert!(matches!(goods.verify(), Err(GoodsError::Imbalance { good: Good::Clothes, .. })));
    }
}
