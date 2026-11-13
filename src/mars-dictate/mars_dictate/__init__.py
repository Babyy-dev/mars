"""mars-dictate: hold the Copilot key and talk; let go and the text is typed where you are.

Speech to text (Parakeet TDT 0.6B v3) and cleanup (Qwen3.5-4B) both run on the GPU through
OpenVINO, from the venv install.sh builds. The daemon (daemon.py) loads them on first use and
drops them when idle. See PLAN.md.
"""
