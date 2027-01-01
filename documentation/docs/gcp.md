# GCP instantiation

Create a confidential VM from the Eviden VM image on GCP; the screenshots below show each console step in order.

## Step by step guide

1. On the GCP Marketplace page of the Eviden VM image (Cosmian Verifiable VM, AMD SEV-SNP), click **Get started**.

<p align="center"><img src="images/GCP/01.png" alt="Step 1: Get started"></p>

2. Name the deployment, choose the zone, keep the **N2D** series with an `n2d-standard` machine type, allow SSH, HTTPS and TCP port 5555 traffic, then click **Deploy**.

<p align="center"><img src="images/GCP/02.png" alt="Step 2: Configuration" ></p>

3. The deployment lists the created VM and its three firewall rules (ports 22, 443 and 5555).

<p align="center"><img src="images/GCP/03.png" alt="Step 3: Completed" ></p>
