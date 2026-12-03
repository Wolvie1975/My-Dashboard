# 2020 Nissan Leaf SV Charging Math Guide

This guide documents the formulas, metrics, and Google Tasks reminder workflow used to calculate the exact charging duration and stop times to maintain your 2020 Nissan Leaf SV at an **85% state of charge (SoC)**.

## 1. Core Constants

* **Target Charge Level:** $85\%$
* **Charger Output Rate:** $6.5\text{ kW}$ (Level 2)
* **Standard Efficiency Factor:** $3.0\text{ minutes per } 1\%$ of battery capacity

## 2. Step-by-Step Calculation

### Step 1: Determine Charge Needed

Subtract your current starting battery percentage from the $85\%$ target:

$$
\text{Charge Needed (\%)} = 85\% - \text{Starting Percentage (\%)}
$$

### Step 2: Calculate Total Charging Minutes

Multiply the percentage needed by the efficiency factor ($3.0\text{ minutes/\%}$):

$$
\text{Total Minutes} = \text{Charge Needed (\%)} \times 3.0
$$

### Step 3: Convert to Hours and Minutes

Divide the total minutes by $60$ to find the hours, with the remainder as minutes:

$$
\text{Hours} = \lfloor \text{Total Minutes} \div 60 \rfloor
$$

$$
\text{Remaining Minutes} = \text{Total Minutes} \bmod 60
$$

### Step 4: Determine Stop Time

Add the calculated hours and minutes to your exact plug-in time:

$$
\text{Stop Time} = \text{Start Time} + \text{Charging Duration}
$$

## 3. Worked Examples

### Example A: Standard Start Time

* **Scenario:** Starting at $57\%$ at $9:00\text{ PM}$
* **Charge Needed:** $85\% - 57\% = 28\%$
* **Total Minutes:** $28 \times 3.0 = 84\text{ minutes}$
* **Duration:** $1\text{ hour and } 24\text{ minutes}$
* **Stop Time:** $9:00\text{ PM} + 1\text{ hr } 24\text{ min} = \mathbf{10:24\text{ PM}}$

### Example B: Adjusted Start Time

* **Scenario:** Same $57\%$ starting charge ($84\text{ minutes}$ needed), plugged in late at $9:11\text{ PM}$
* **Stop Time:** $9:11\text{ PM} + 1\text{ hr } 24\text{ min} = \mathbf{10:35\text{ PM}}$

## 4. Google Tasks Integration Workflow

Because the 2020 Nissan Leaf does not have a built-in charge-limit cutoff at $85\%$, each calculation pairs with a scheduled Google Task to alert you when to manually stop the session.

### Task Parameters

* **Task Title:** `Turn off car charger`
* **Date:** Same evening as the plug-in session (rolling over to the next calendar day if the stop time passes midnight)
* **Scheduled Time:** Exact calculated **Stop Time** (in local time, CST/CDT)

### Execution & Adjustment Workflow

1. **Initial Scheduling:** Provide your starting battery percentage and planned plug-in time (e.g., *"57% at 9pm"*). The assistant calculates the duration and generates the scheduled reminder for the exact stop time.
2. **Plug-In Verification:** Connect the charging cable at your planned start time and confirm the Level 2 charger stabilizes at $\sim 6.5\text{ kW}$.
3. **Real-Time Updates (If Needed):** If you plug in earlier or later than planned (e.g., *"I plugged in at 911pm"*), the total duration remains unchanged—the assistant simply shifts the stop time by the difference and updates your scheduled task.
4. **Completion:** When the Google Task notification triggers at the stop time, unplug or stop the charger via your EVSE app to lock in the $85\%$ target.

## 5. Cold-Weather Adjustments

Because Level 2 charging ($6.5\text{ kW}$) generates relatively low thermal load, the standard $3.0\text{ min/\%}$ rate holds steady through mild and chilly temperatures. Adjust the multiplier only if the vehicle is parked outdoors in deep cold and the dashboard battery temperature gauge drops to 3 bars or fewer:

| Temperature Range | Battery Condition | Multiplier ($\text{min/\%}$) | Impact on a $20\%$ Charge |
| :--- | :--- | :--- | :--- |
| $32^\circ\text{F}$ **and above** | Normal / Garaged | $3.0$ | $60\text{ minutes}$ (Baseline) |
| $15^\circ\text{F} - 31^\circ\text{F}$ | Cold-soaked outdoors | $3.2 - 3.5$ | $64 - 70\text{ minutes}$ ($+4\text{ to } 10\text{ min}$) |
| **Below** $15^\circ\text{F}$ | Battery heater active | $3.8 - 4.5$ | $76 - 90\text{ minutes}$ ($+16\text{ to } 30\text{ min}$) |