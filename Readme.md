Соберите утилиту и проверьте, что распакованные данные побитово совпадают с оригиналом на /dev/md0:
```bash
cd /home/ilya/zeta-pack
nix-shell -p cargo rustc pkg-config zstd --run 'cargo build --release'

# Тест на первых 100 МБ: сжатие -> распаковка -> сравнение SHA256
head -c 104857600 /dev/md0 | sha256sum
head -c 104857600 /dev/md0 | ./target/release/zeta-pack compress 3 32 | ./target/release/zeta-pack decompress | sha256sum
```
Хеши должны полностью совпасть, а заодно можно посмотреть коэффициент сжатия на 1 ГБ).

Вывод:
```bash
[root@nixos:/home/ilya/zeta-pack]# cd /home/ilya/zeta-pack
nix-shell -p cargo rustc pkg-config zstd --run 'cargo build --release'

head -c 104857600 /dev/md0 | sha256sum
head -c 104857600 /dev/md0 | ./target/release/zeta-pack compress 3 32 | ./target/release/zeta-pack decompress | sha256sum
   Compiling zstd-safe v7.4.2
   Compiling zstd-sys v2.2.0+zstd.1.6.0
   Compiling zstd v0.13.6
   Compiling zeta-pack v0.1.0 (/home/ilya/zeta-pack)
    Finished `release` profile [optimized] target(s) in 11.99s
513c18cc15de584a8bd6f5a97b9920b998b35160cc09bf43702cccee898694c2  -
513c18cc15de584a8bd6f5a97b9920b998b35160cc09bf43702cccee898694c2  -
```

# Запуск сжатия /dev/md0 в фоне (tmux)

Запустите упаковку 2 898 205 174 056 байт с /dev/md0 на диск /mnt/sdi2 (где свободно 1,7 ТиБ):
```bash
nix-shell -p tmux pv --run 'tmux new-session -d -s md0_pack "
  head -c 2898205174056 /dev/md0 | \
  pv -s 2898205174056 | \
  /home/ilya/zeta-pack/target/release/zeta-pack compress 3 64 > /mnt/sdi2/zeta_md0.zpack && \
  printf \"[INFO] Сжатие /dev/md0 завершено. Триумф\n\"
```

```bash
nix-shell -p tmux --run "tmux attach -t md0_pack"
Внутри сессии, чтобы отключиться, не прерывая работу процесса, 
нажмите Ctrl + B, отпустите, затем D.

# Быстрая проверка, что весь архив читается и декодируется без единой ошибки
/home/ilya/zeta-pack/target/release/zeta-pack decompress < /mnt/sdi2/zeta_md0.zpack > /dev/null && echo "Архив валиден!"
```

# Форматирование /dev/md0 (8,7 ТБ) под прием второго массива
```bash
mkfs.ext4 -m 0 /dev/md0
mkdir -p /mnt/raid
mount /dev/md0 /mnt/raid
df -h /mnt/raid
```

# Сжатие и перенос /dev/sda (15,3 ТБ)
вынес в отдельный файл `TRANSFER_GUIDE.md`


# Сборка и запуск проверки архива /mnt/sdi2/zeta_md0.zpack

```bash
cd /home/ilya/zeta-pack
nix-shell -p cargo rustc pkg-config zstd --run '
  cargo build --release --example analyze && \
  ./target/release/examples/analyze /mnt/sdi2/zeta_md0.zpack
'
```

# Проверяем
```bash
/home/ilya/zeta-pack/target/release/examples/analyze /mnt/sdi2/zeta_md0.zpack
/home/ilya/zeta-pack/target/release/examples/analyze /mnt/raid/zeta_sda_a100.zpack
```