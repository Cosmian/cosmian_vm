# AWS instantiation

Create a confidential VM from the Eviden VM image on AWS; the screenshots below show each console step in order.

## Step by step guide

1. On the AWS Marketplace page of the Eviden VM image (Cosmian Verifiable VM, AMD SEV-SNP), click **Launch new instance**.

<p align="center"><img src="images/AWS/01.png" alt="Step 1: Launch a new instance"></p>

2. Keep the **x86_64 Amazon Machine Image** delivery method, choose the software version and region, then click **Continue to launch through EC2**.

<p align="center"><img src="images/AWS/02.png" alt="Step 2: Configure instance" ></p>

3. In **Launch an instance**, check that an AMD SEV-SNP instance type is selected (M6a, C6a or R6a, for example `c6a.large`), keep the three firewall rules (SSH, custom TCP and HTTPS) selected, and set **AMD SEV-SNP** to **Enabled** under **Advanced details**. Then launch the instance.

<p align="center"><img src="images/AWS/03.png" alt="Step 3: Configure instance" ></p>

4. The launch log reports **Success** once the instance is initiated.

<p align="center"><img src="images/AWS/04.png" alt="Step 4: Launch succeeded" ></p>
