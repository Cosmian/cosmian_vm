# Azure instantiation

Create a confidential VM from the Eviden VM image on Azure; the screenshots below show each console step in order.

## Step by step guide

1. On the Azure Marketplace page of the Eviden VM image (Cosmian Verifiable VM), click **Get It Now**.

<p align="center"><img src="images/Azure/01.png" alt="Step 1: Get Eviden Verifiable VM"></p>

2. In **Create this app in Azure**, check the software plan (AMD SEV-SNP) and click **Continue**.

<p align="center"><img src="images/Azure/02.png" alt="Step 2: Continue" ></p>

3. Keep the plan and click **Create**.

<p align="center"><img src="images/Azure/03.png" alt="Step 3: Create" ></p>

4. In the **Basics** tab, set **Security type** to **Confidential virtual machines** and pick a confidential **Size**: `Standard_DCas_v5` or `Standard_DCads_v5` for AMD SEV-SNP (for example `Standard_DC2ads_v5`).

<p align="center"><img src="images/Azure/04.png" alt="Step 4: Basics" ></p>

5. In the **Disks** tab, leave **Encryption at host** and **Confidential OS disk encryption** unselected.

<p align="center"><img src="images/Azure/05.png" alt="Step 5: No additional encryption at host" ></p>

6. In the **Review + create** tab, wait for **Validation passed** and click **Create**.

<p align="center"><img src="images/Azure/06.png" alt="Step 6: Create" ></p>

7. The deployment overview shows **Your deployment is complete**; click **Go to resource** to open the VM.

<p align="center"><img src="images/Azure/07.png" alt="Step 7: Completed" ></p>
