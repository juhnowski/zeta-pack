# Инструкция: сжатие и перенос сырых данных `f64` с сервера `192.168.2.233` на `192.168.2.229`

Пайплайн читает сырой непрерывный массив 64-битных чисел с плавающей точкой (`float64`, `little-endian`) с блочного устройства `/dev/sda` на сервере `233`, сжимает его «на лету» связкой **`delta + byte-shuffle + zstd`** через утилиту `zeta-pack` (коэффициент сжатия ~17x) и записывает по SSH на RAID0-массив `/mnt/raid` сервера `229`.

---

## 1. Предварительная проверка на принимающем сервере (`192.168.2.229`)

Убедитесь, что целевой массив `/dev/md0` смонтирован в `/mnt/raid` и на нем достаточно свободного места:

```bash
mountpoint -q /mnt/raid || mount /dev/md0 /mnt/raid
df -h /mnt/raid
```

*(Если массив `/dev/md0` требует предварительной очистки и форматирования: `mkfs.ext4 -m 0 /dev/md0 && mkdir -p /mnt/raid && mount /dev/md0 /mnt/raid`).*

---

## 2. Настройка SSH-доступа без пароля (`233` -> `229`)

Выполняется **один раз** от имени `root` на сервере `192.168.2.233`:

```bash
# 1. Генерация ключа Ed25519 (если отсутствует)
ls -la /root/.ssh/id_ed25519.pub || ssh-keygen -t ed25519 -N "" -f /root/.ssh/id_ed25519

# 2. Копирование публичного ключа на сервер 229
ssh-copy-id -i /root/.ssh/id_ed25519.pub root@192.168.2.229

# 3. Проверка беспарольного входа
ssh -o BatchMode=yes root@192.168.2.229 "hostname && df -h /mnt/raid"
```

---

## 3. Сборка утилиты `zeta-pack` на сервере `192.168.2.233`

На NixOS бинарные файлы привязаны к путям в локальном `/nix/store`, поэтому `zeta-pack` должен быть скомпилирован непосредственно на сервере `233`:

```bash
# Если исходников еще нет на 233, скопировать их с 229:
# scp -r root@192.168.2.229:/home/ilya/zeta-pack /home/ilya/zeta-pack

cd /home/ilya/zeta-pack
rm -rf target
nix-shell -p cargo rustc pkg-config zstd --run 'cargo build --release'
```

---

## 4. Скрипт потокового сжатия и передачи (`/home/ilya/transfer_sda.sh`)

Создайте или обновите скрипт на сервере `192.168.2.233` (при необходимости измените имя выходного файла на `229`):

```bash
cat << 'EOF' > /home/ilya/transfer_sda.sh
#!/usr/bin/env bash
set -euo pipefail

SOURCE_DEV="/dev/sda"
TARGET_HOST="root@192.168.2.229"
TARGET_FILE="/mnt/raid/zeta_sda_a100.zpack"
ZSTD_LEVEL=3
ZSTD_THREADS=64

DISK_SIZE=(blockdev --getsize64 "SOURCE_DEV")
echo "[INFO] Источник: \(SOURCE_DEV (\)DISK_SIZE байт)"
echo "[INFO] Назначение: \(TARGET_HOST:\)TARGET_FILE"

pv -s "\(DISK_SIZE" "\)SOURCE_DEV" | \
  /home/ilya/zeta-pack/target/release/zeta-pack compress "\(ZSTD_LEVEL" "\)ZSTD_THREADS" | \
  ssh -o BatchMode=yes "\(TARGET_HOST" "cat > \)TARGET_FILE"

printf "[INFO] Перенос и сжатие завершены. Триумф\n"
EOF

chmod +x /home/ilya/transfer_sda.sh
```

> **Примечание:** Если на `/dev/sda` записан не весь диск, а известное точное число байт `<BYTES>`, замените строку `pv -s "$DISK_SIZE" "$SOURCE_DEV"` на:
> ```bash
> head -c <BYTES> "\$SOURCE_DEV" | pv -s <BYTES> | \
> ```

---

## 5. Запуск в фоновой сессии `tmux` (сервер `192.168.2.233`)

Важно запускать `tmux` из окружения с `pv` в `PATH` и явно передавать `TMPDIR=/tmp`, чтобы избежать удаления временной директории `nix-shell`:

```bash
nix-shell -p tmux pv --run '
  tmux kill-session -t sda_transfer 2>/dev/null || true
  TMPDIR=/tmp tmux new-session -d -s sda_transfer "/home/ilya/transfer_sda.sh"
  tmux set-option -t sda_transfer remain-on-exit on
'
```

### Команды мониторинга и управления
* **Подключиться к сессии `tmux` на `233`:**
  ```bash
  nix-shell -p tmux --run "tmux attach -t sda_transfer"
  ```
* **Отключиться от `tmux`, не останавливая процесс:** нажать `Ctrl + B`, отпустить, затем нажать `D`.
* **Проверить размер растущего файла на сервере `229`:**
  ```bash
  ls -lh /mnt/raid/zeta_sda_a100.zpack && df -h /mnt/raid
  ```

---

## 6. Проверка целостности архива после переноса (сервер `192.168.2.229`)

После завершения передачи убедитесь, что архив читается и декодируется без ошибок:

```bash
# Быстрая проверка потока распаковки без записи на диск
/home/ilya/zeta-pack/target/release/zeta-pack decompress < /mnt/raid/zeta_sda_a100.zpack > /dev/null && echo "Архив валиден!"

# Или полный прогон с подсчетом нулей и проверкой монотонности через пример analyze
cd /home/ilya/zeta-pack
nix-shell -p cargo rustc pkg-config zstd --run '
  cargo build --release --example analyze && \
  ./target/release/examples/analyze /mnt/raid/zeta_sda_a100.zpack
'
```
## 7. Обратная распаковка `.zpack` в сырой массив `f64`

### Вариант А. Локальная распаковка на сервере `192.168.2.229` (в файл или на блочное устройство)

> **Внимание:** Перед записью на блочное устройство (например, `/dev/sdX`) убедитесь, что оно не смонтировано (`umount /dev/sdX`), не содержит системных разделов и его объем не меньше исходного размера данных (~2,62 ТиБ).

```bash
nix-shell -p tmux pv --run '
  TMPDIR=/tmp tmux new-session -d -s zpack_restore "
    /home/ilya/zeta-pack/target/release/zeta-pack decompress < /mnt/raid/zeta_sda_a100.zpack | \
    pv | \
    dd of=/dev/sdX bs=16M oflag=direct status=none && \
    printf \"[INFO] Распаковка на диск завершена. Триумф\n\"
  "
  tmux set-option -t zpack_restore remain-on-exit on
'
```
*(Если нужно распаковать в обычный файл на файловой системе, замените `dd of=/dev/sdX bs=16M oflag=direct status=none` на `cat > /mnt/raid/zeta_sda_a100.raw`).*

---

### Вариант Б. Потоковая распаковка по сети обратно на `/dev/sda` сервера `192.168.2.233`

Если нужно восстановить данные напрямую на диск `/dev/sda` сервера `233` без сохранения промежуточного 2,62 ТиБ файла на `229` (запускается с сервера `229` в фоновом `tmux`):

```bash
nix-shell -p tmux pv --run '
  TMPDIR=/tmp tmux new-session -d -s zpack_restore_remote "
    /home/ilya/zeta-pack/target/release/zeta-pack decompress < /mnt/raid/zeta_sda_a100.zpack | \
    pv | \
    ssh -o BatchMode=yes root@192.168.2.233 \"dd of=/dev/sda bs=16M oflag=direct status=none\" && \
    printf \"[INFO] Удаленная распаковка на 233 завершена. Триумф\n\"
  "
  tmux set-option -t zpack_restore_remote remain-on-exit on
'
```

### Контроль процесса распаковки
* **Подключиться к сессии `tmux`:**
  ```bash
  nix-shell -p tmux --run "tmux attach -t zpack_restore"
  ```
* **Отключиться без остановки процесса:** `Ctrl + B`, отпустить, затем `D`.
