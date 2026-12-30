# <img src="data/icons/scalable/apps/io.github.evilx.GoWeather.svg" width="48" height="48" align="center" alt=""> GoWeather

**Русский** | [English](README.md)

[![Latest release](https://img.shields.io/github/v/release/EvilX/goweather)](https://github.com/EvilX/goweather/releases/latest)
[![Sponsor](https://img.shields.io/github/sponsors/EvilX?label=Sponsor&logo=GitHub)](https://github.com/sponsors/EvilX)

Погода ваших местоположений в верхней панели GNOME.

- В верхней панели видна температура в местоположении по умолчанию, а в меню — до 12 местоположений
  и прогноз на 5 часов для местоположения по умолчанию.
- Клик по местоположению открывает окно: погода сейчас, ближайшие 24 часа, 14 дней, восход и заход солнца
  и луны, фаза луны. Клик по дню раскрывает подробности.
- Официальные предупреждения об опасной погоде в Европе с уведомлением и подсказки по прогнозу
  во всём мире.
- Фон окна показывает погоду. Он движется, пока окно активно, если в системе не выключена анимация
  и есть аппаратное ускорение графики. Без OpenGL остаётся простой градиент.

## Установка

Нужен GNOME 50 или 51. Новые версии приходят вместе с обновлениями системы.

Fedora 45 (x86_64 и aarch64):

```sh
sudo dnf config-manager addrepo --from-repofile=https://evilx.github.io/goweather/goweather.repo
sudo dnf install goweather
```

Ubuntu 26.04 (amd64 и arm64):

```sh
sudo install -d /etc/apt/keyrings
curl -fsSL https://evilx.github.io/goweather/key.gpg | sudo tee /etc/apt/keyrings/goweather.gpg > /dev/null
echo "deb [signed-by=/etc/apt/keyrings/goweather.gpg] https://evilx.github.io/goweather/deb $(. /etc/os-release && echo $VERSION_CODENAME) main" \
  | sudo tee /etc/apt/sources.list.d/goweather.list
sudo apt update && sudo apt install goweather
```

Пакеты есть и в [последнем выпуске](https://github.com/EvilX/goweather/releases/latest).

Пакет ставит расширение GoWeather в системную папку `/usr/share/gnome-shell/extensions`, поэтому
оно доступно всем пользователям. Каждому нужно выйти из сеанса, войти снова и включить его
в приложении «Расширения» или командой:

```sh
gnome-extensions enable goweather@leonid.nasedkin
```

Если раньше вы ставили GoWeather через `./install.sh`, сначала запустите `./uninstall.sh`: копия
в домашней папке важнее пакета.

## Местоположения

Местоположения перечислены в боковой панели окна. В узком окне её открывает кнопка слева
в заголовке. Введите название, чтобы найти и добавить местоположение. Порядок меняется
перетаскиванием. Первое выбрано по умолчанию, его погода видна в верхней панели.

Кнопка вверху боковой панели определяет, где вы находитесь, через системную службу геолокации
(GeoClue). Она работает только по нажатию, GNOME может спросить разрешение. Координаты округляются
примерно до километра и отправляются в [Nominatim](https://nominatim.openstreetmap.org/), чтобы
узнать название места. Прогноз для любого местоположения запрашивается у Open-Meteo по координатам.

Погода обновляется каждые 30 минут и после сна, по одному местоположению в минуту. Пункт меню
**Обновить** загружает всё сразу, кроме того, что без ошибок получено меньше минуты назад. Без сети GoWeather показывает последние данные
и время, когда они получены.

Кнопка с глобусом в заголовке открывает в браузере осадки вокруг местоположения на сайте
[maps.open-meteo.com](https://maps.open-meteo.com/). Ветер и другие слои выбираются уже там. Адрес
страницы содержит координаты местоположения.

## Предупреждения

В Европе GoWeather показывает официальные предупреждения национальных метеослужб, которые собирает
[MeteoAlarm](https://meteoalarm.org/): плашку цвета уровня (жёлтую, оранжевую или красную) над
прогнозом и значок в боковой и верхней панелях. Клик по плашке раскрывает текст метеослужбы, на
вашем языке или английском, если он есть. О новом предупреждении приходит одно уведомление, ещё одно —
только если уровень повысился.

- [Ленты](https://feeds.meteoalarm.org/) стран, где есть ваши местоположения, проверяются каждые
  5 минут. MeteoAlarm охватывает 39 стран, в том числе Израиль и Украину, но не Россию и не Турцию.
- Чтобы узнать район местоположения, служба определяет страну через Open-Meteo или Nominatim и один
  раз загружает [границы районов](https://gitlab.com/meteoalarm-pm-group/documents) (31 МБ, но не
  через подключение с оплатой по трафику).
- Для Латвии, Люксембурга и Швейцарии в файле границ нет районов на суше, поэтому предупреждений
  там может не быть.

Между GoWeather и сайтом [www.meteoalarm.org](https://meteoalarm.org/) возможны задержки. Самые свежие
сведения смотрите на этом сайте.

Во всём мире GoWeather ещё и подсказывает по прогнозу на ближайшие 24 часа: порывы ветра от 17 м/с,
30 мм дождя, 10 см снега, гроза, ледяной дождь, жара от 35 °C и мороз от −25 °C. Это не официальные
предупреждения, поэтому у них нет ни цвета, ни уведомлений.

## Настройки

Единицы и язык берутся из системы. Выбрать °C или °F, м/с, км/ч или мили в час, английский,
русский или греческий можно в меню окна → **Настройки**. Там же
выбирается, как часто обновлять погоду: каждые 15 минут, 30 минут или каждый час.

Местоположения и настройки хранятся в `~/.config/goweather/config.json`:

```json
{
  "locations": [
    {
      "id": "2950159",
      "name": "Берлин",
      "region": "Берлин",
      "country": "Германия",
      "latitude": 52.52437,
      "longitude": 13.41053
    }
  ],
  "settings": {
    "temperature": "celsius",
    "wind": "ms",
    "lang": "ru",
    "update_minutes": 30
  }
}
```

`null` вместо единицы или языка означает «как в системе». Файл читается при запуске службы.

## Как это устроено

- `goweatherd` загружает прогнозы и раздаёт их по D-Bus, который сам его и запускает.
- `goweather` — это окно. `goweather goweather://location/<id>` открывает нужное местоположение.
- Расширение GNOME Shell рисует меню в верхней панели. В сеть оно не ходит.

## Сборка из исходников

Нужны Rust 1.92 или новее, GTK 4.20+ и libadwaita 1.8+ с пакетами для разработки:
`gtk4-devel libadwaita-devel` в Fedora, `libgtk-4-dev libadwaita-1-dev` в Ubuntu. Для сборки пакетов
нужны ещё `rpm-build desktop-file-utils appstream` в Fedora и `build-essential pkg-config dpkg-dev
desktop-file-utils appstream` в Ubuntu.

```sh
./install.sh              # собрать и установить в ~/.local
./uninstall.sh            # удалить, местоположения и настройки останутся
./packaging/build-rpm.sh  # RPM в target/rpmbuild/RPMS
./packaging/build-deb.sh  # deb в target/deb, для той Ubuntu, где запущен
```

Тесты запускает `cargo test`. Тексты в коде английские, переводы лежат в `src/ru.rs` и `src/el.rs`. Если перевода
не хватает, тест не пройдёт.

Для новой версии поменяйте её в `Cargo.toml` и `packaging/goweather.spec`, добавьте в `%changelog`
и в `data/io.github.evilx.GoWeather.metainfo.xml`. Метка `v*` публикует выпуск и репозитории dnf
и apt.

## Лицензия

Copyright 2026 Leonid Nasedkin.

Распространяется по лицензии [Apache 2.0](LICENSE).

Данные о погоде: [Open-Meteo.com](https://open-meteo.com/) (CC BY 4.0). Официальные предупреждения:
EUMETNET – [MeteoAlarm](https://meteoalarm.org/)
([условия](https://meteoalarm.org/en/live/page/terms-and-conditions), равносильные CC BY 4.0,
с дополнительными требованиями). Названия мест, найденных
службой геолокации, © участники [OpenStreetMap](https://www.openstreetmap.org/copyright). В значках мороси и ледяного
дождя использовано облако из [темы значков Adwaita](https://gitlab.gnome.org/GNOME/adwaita-icon-theme)
(CC BY-SA 3.0 или LGPL 3).
