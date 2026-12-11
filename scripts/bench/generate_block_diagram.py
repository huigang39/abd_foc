from pathlib import Path
import matplotlib
matplotlib.use("Agg")
import matplotlib.pyplot as plt
from matplotlib.patches import FancyBboxPatch, FancyArrowPatch

plt.rcParams["font.sans-serif"] = ["Microsoft YaHei", "SimHei", "DejaVu Sans"]
plt.rcParams["axes.unicode_minus"] = False

OUT = Path("project/NEO_75H_LD/bench/final_report_20261208/力矩闭环与补偿总控制框图.png")

fig, ax = plt.subplots(figsize=(16, 9.6))
ax.set_xlim(0, 16)
ax.set_ylim(0, 9.6)
ax.axis("off")

def box(x, y, w, h, text, fc="#eaf2ff", ec="#2b579a", fontsize=9.2, bold=False):
    p = FancyBboxPatch((x, y), w, h, boxstyle="round,pad=0.08,rounding_size=0.12",
                       facecolor=fc, edgecolor=ec, linewidth=1.6, zorder=3)
    ax.add_patch(p)
    ax.text(x + w/2, y + h/2, text, ha="center", va="center",
            fontsize=fontsize, fontweight="bold" if bold else "normal", color="#111111", zorder=4)

def circle(x, y, r, text):
    c = plt.Circle((x, y), r, facecolor="#ffffff", edgecolor="#222222", linewidth=1.6, zorder=4)
    ax.add_patch(c)
    ax.text(x, y, text, ha="center", va="center", fontsize=11, fontweight="bold", zorder=5)

def arrow(x1, y1, x2, y2, label="", lx=None, ly=None, color="#222222"):
    a = FancyArrowPatch((x1, y1), (x2, y2), arrowstyle="-|>,head_length=7,head_width=4",
                        color=color, linewidth=1.4, zorder=2)
    ax.add_patch(a)
    if label:
        tx = (x1 + x2)/2 if lx is None else lx
        ty = (y1 + y2)/2 + 0.18 if ly is None else ly
        ax.text(tx, ty, label, ha="center", va="center", fontsize=8.4, color=color,
                bbox=dict(boxstyle="round,pad=0.1", fc="white", ec="none", alpha=0.85), zorder=5)

ax.text(8.0, 9.2, "NEO_75H_LD 力矩闭环, 标零, 摩擦补偿, 倍频补偿与 DOB 总体控制框图",
        ha="center", va="center", fontsize=14, fontweight="bold", color="#111111")

# --- Row 1 (y = 6.6..7.7): Forward Path ---
box(0.2, 6.65, 1.9, 1.05, "目标力矩指令\nτ_req\n指令低通 + 斜率限幅\n→ τ_ref", fc="#f3f4f6", ec="#4b5563", fontsize=8.6)
circle(2.8, 7.18, 0.24, "+")
ax.text(2.54, 6.80, "−", fontsize=11, fontweight="bold")

box(3.4, 6.65, 2.15, 1.05, "比例反馈 + 前馈\nτ_ref +\nKt · (τ_ref − τ_meas)", fc="#dbeafe", ec="#1d4ed8", fontsize=9.0, bold=True)
circle(6.25, 7.18, 0.28, "Σ")

box(7.1, 6.65, 2.2, 1.05, "力矩限幅与电流标定\nclamp(±limit_nm)\n查表 τ_cmd → Iq_ref", fc="#fef3c7", ec="#b45309", fontsize=8.7)
box(9.85, 6.65, 2.35, 1.05, "电流环 FOC + 执行器\n电机 + 51:1 谐波减速器\n+ 负载端力矩传感器", fc="#fee2e2", ec="#b91c1c", fontsize=8.8, bold=True)
box(12.8, 6.65, 2.85, 1.05, "1. 传感器标零与增益校正\n(τ_raw − zero_nm) · gain\n正反转双向标零消除静摩擦", fc="#dcfce7", ec="#15803d", fontsize=8.6, bold=True)

arrow(2.1, 7.18, 2.56, 7.18, "τ_ref")
arrow(3.04, 7.18, 3.4, 7.18, "e_τ")
arrow(5.55, 7.18, 5.97, 7.18)
arrow(6.53, 7.18, 7.1, 7.18, "τ_cmd")
arrow(9.3, 7.18, 9.85, 7.18, "Iq_ref")
arrow(12.2, 7.18, 12.8, 7.18, "τ_raw")

# --- Row 2 (y = 4.25..5.35): Harmonic Comp, Feedback Filter, Rate Damping ---
box(12.8, 4.25, 2.85, 1.15, "3. 倍频补偿 (1/2/4/8 阶)\n输入电机角 θ_m 与转速 ω_m\n输出谐波估计 τ_harm\n(带延迟补偿与奈奎斯特渐退)", fc="#e0e7ff", ec="#4338ca", fontsize=8.4, bold=True)
circle(11.85, 4.82, 0.24, "+")
ax.text(12.16, 4.53, "−", fontsize=11, fontweight="bold")

box(8.85, 4.25, 2.35, 1.15, "反馈低通与测量滤波\n一阶低通 filter_fc (400 Hz)\n测量低通 meas_fc (400 Hz)\n→ τ_meas", fc="#f3e8ff", ec="#7e22ce", fontsize=8.5)
box(5.15, 4.25, 2.45, 1.15, "力矩变化率阻尼 (−)\n−Ks · LPF(dτ_meas/dt)\n微分低通 rate_fc = 50 Hz", fc="#dbeafe", ec="#1d4ed8", fontsize=8.6)

# Sensor corrected torque -> + junction of harmonic subtraction
ax.plot([14.22, 14.22, 11.85], [6.65, 5.95, 5.95], color="#15803d", linewidth=1.4)
arrow(11.85, 5.95, 11.85, 5.06, "标零后力矩", lx=13.0, ly=6.12, color="#15803d")
arrow(12.8, 4.82, 12.09, 4.82, "τ_harm", lx=12.45, ly=5.04, color="#4338ca")
arrow(11.61, 4.82, 11.2, 4.82, "τ_corr", lx=11.4, ly=5.06)
arrow(8.85, 4.82, 7.6, 4.82, "τ_meas", lx=8.22, ly=5.02, color="#1d4ed8")

# Rate damping into Σ (clean vertical + short elbow)
ax.plot([6.25, 6.25], [5.4, 6.9], color="#1d4ed8", linewidth=1.4)
arrow(6.25, 6.3, 6.25, 6.9, "−Ks·dτ/dt", lx=5.75, ly=6.12, color="#1d4ed8")

# Main negative feedback from τ_meas back to input comparator
ax.plot([8.22, 8.22, 2.8], [4.82, 3.85, 3.85], color="#1d4ed8", linewidth=1.4)
arrow(2.8, 3.85, 2.8, 6.94, "τ_meas (主负反馈)", lx=2.0, ly=5.3, color="#1d4ed8")

# --- Row 3 (y = 1.85..3.30): Velocity Damping, Friction Comp, DOB ---
box(0.25, 1.85, 4.35, 1.45, "相对速度阻尼(独立输出滤波)(−)\n电机速度滤波: vel_fc = 200 Hz(保留高频阻尼)\n输出速度滤波: out_vel_fc = 20 Hz(降噪 5 倍)\n输出: −Kv · (ω_m / 51 − ω_out)", fc="#cffafe", ec="#0e7490", fontsize=8.5, bold=True)

box(5.0, 1.85, 4.35, 1.45, "2. 摩擦前馈补偿 (+)\nStribeck + 库仑 + 粘性模型\nτ_fric = gain·[τ_c+(τ_s−τ_c)e^(−(ω/ω_s)²)]·sign(ω)\n       + gain·B·ω(经限幅与变化率平滑)", fc="#fef9c3", ec="#a16207", fontsize=8.3, bold=True)

box(9.75, 1.85, 5.9, 1.45, "4. 扰动观测器 DOB (+)\n残差 r = LPF(τ_em − τ_fric) − LPF(τ_corr) − LPF(J·α)\nQ 滤波: dob_fc (10–12 Hz), 限幅 ±30 Nm, 斜率 128 Nm/s\n抗饱和冻结(进入限幅时停止积分并平滑退零)", fc="#fce7f3", ec="#be185d", fontsize=8.4, bold=True)

# Route all 3 bottom signals cleanly through open corridors into Σ(6.25, 7.18) without crossing any boxes!
# 1) Relative velocity damping -> left corridor x=4.65 -> y=6.05 -> Σ
ax.plot([2.4, 2.4, 4.65, 4.65, 5.98], [3.3, 3.6, 3.6, 6.18, 6.95], color="#0e7490", linewidth=1.4)
arrow(5.45, 6.64, 6.01, 6.98, "−Kv·Δω", lx=4.95, ly=6.1, color="#0e7490")

# 2) Friction feedforward -> middle gap x=7.85 -> y=5.85 -> x=6.45 -> Σ
ax.plot([7.15, 7.15, 7.9, 7.9, 6.52], [3.3, 3.55, 3.55, 5.88, 6.95], color="#a16207", linewidth=1.35, linestyle="--")
arrow(7.0, 6.57, 6.48, 6.98, "+τ_fric", lx=7.38, ly=5.95, color="#a16207")

# 3) DOB -> right gap x=8.55 -> y=6.12 -> x=6.55 -> Σ
ax.plot([12.7, 12.7, 8.55, 8.55, 6.58], [3.3, 3.68, 3.68, 6.15, 7.05], color="#be185d", linewidth=1.4)
arrow(7.35, 6.7, 6.53, 7.06, "+τ_dob", lx=8.1, ly=6.28, color="#be185d")

# --- Footer Parameter Summary ---
footer = (
    "[实测推荐参数速查]  1. 正反转标零: zero_nm = 6.6818 (gain = −1.22, 静态中点偏差 0.058 Nm)  |  "
    "2. 摩擦辨识: 库仑 0.968 Nm, 粘性 0.853 Nm·s/rad, 静摩擦 +0.970/−1.385 Nm, ω_s = 0.0168 rad/s\n"
    "3. 倍频辨识: 2 阶 cos=−0.0520 / sin=−0.0830 Nm (幅值 0.098 Nm, 2 倍频抑制 87.6%)  |  "
    "4. 力矩闭环(高阻尼宽频): Kt=2.4, Ks=0.006, Kv=65, dob_fc=10 Hz, dob_lim=30 Nm, out_vel_fc=20 Hz (带偏置带宽 > 60 Hz)"
)
box(0.25, 0.2, 15.4, 1.2, footer, fc="#f8fafc", ec="#64748b", fontsize=8.7)

fig.tight_layout()
fig.savefig(OUT, dpi=180)
plt.close(fig)
print("Saved polished block diagram:", OUT)
