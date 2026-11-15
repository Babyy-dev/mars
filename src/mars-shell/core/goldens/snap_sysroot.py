import glob
import os
import shutil
import sys

FILES = [
    "sys/firmware/acpi/platform_profile",
    "sys/firmware/acpi/platform_profile_choices",
    "sys/class/power_supply/*/type",
    "sys/class/power_supply/*/online",
    "sys/class/power_supply/*/uevent",
    "sys/class/power_supply/*/current_now",
    "sys/class/power_supply/BAT*/status",
    "sys/class/power_supply/BAT*/capacity",
    "sys/class/power_supply/BAT*/charge_now",
    "sys/class/power_supply/BAT*/charge_full",
    "sys/class/power_supply/BAT*/charge_full_design",
    "sys/class/power_supply/BAT*/voltage_now",
    "sys/class/power_supply/BAT*/cycle_count",
    "sys/class/power_supply/BAT*/charge_control_end_threshold",
    "sys/class/firmware-attributes/samsung-galaxybook/attributes/*/current_value",
    "sys/class/typec/port[0-9]/power_role",
    "sys/class/typec/port[0-9]/power_operation_mode",
    "sys/class/typec/port[0-9]-partner/supports_usb_power_delivery",
    "sys/class/hwmon/*/name",
    "sys/class/hwmon/*/temp1_input",
    "sys/class/powercap/intel-rapl:0/max_energy_range_uj",
    "sys/devices/system/cpu/cpuidle/low_power_idle_system_residency_us",
    "proc/loadavg",
]


def main(out: str) -> None:
    if os.path.exists(out):
        shutil.rmtree(out)
    for pattern in FILES:
        for src in sorted(glob.glob("/" + pattern)):
            try:
                with open(src, "rb") as f:
                    data = f.read(65536)
            except OSError as e:
                print(f"skip {src}: {e.strerror}", file=sys.stderr)
                continue
            if src.endswith("/uevent"):
                data = b"".join(line for line in data.splitlines(keepends=True)
                                if not line.startswith(b"POWER_SUPPLY_SERIAL_NUMBER="))
            dst = os.path.join(out, src.lstrip("/"))
            os.makedirs(os.path.dirname(dst), exist_ok=True)
            with open(dst, "wb") as f:
                f.write(data)


if __name__ == "__main__":
    main(sys.argv[1])
